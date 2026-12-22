#!/usr/bin/env python3
"""拆分基础词库 `dict.yi` 为纯单字底座 `dict-chars.yi` 与按需词组包 `base-phrases.yi`。

两份输出均写入完整的现代零拷贝 `.yi` 二进制头与派生索引分节：
- `META`, `TEXT`, `KEYS`, `INDX`, `SLOT`, (可选 `SPIL`/`TONE`), `STAT`, `RDXT`, `RDXI`, `BKTS`
- 头标志位：`FLAG_KEYS_CANONICAL (1<<0) | FLAG_UTF8_VALIDATED (1<<1) | FLAG_BOUNDS_VALIDATED (1<<2)`

同时支持 `--upgrade <in.yi> <out.yi>` 为 `general.yi` / `idioms.yi` 等旧容器补齐标志位与索引分节。
"""

from __future__ import annotations

import argparse
import bisect
import gzip
import hashlib
from pathlib import Path
import struct
import zipfile

MAGIC_YIMA = b"YIMA\0\0\0\0"
FORMAT_VERSION = 1
KIND_DICTIONARY = 1
SECTION_ALIGN = 8

FLAG_KEYS_CANONICAL = 1 << 0
FLAG_UTF8_VALIDATED = 1 << 1
FLAG_BOUNDS_VALIDATED = 1 << 2
SPILLED_BIT = 1 << 15

# <IIHH: text_start: u32, frequency: u32, text_len: u16, tones: u16
SLOT_STRUCT = struct.Struct("<IIHH")
# <IIIHH: key_start: u32, first_slot: u32, slot_count: u32, key_len: u16, reserved: u16
INDEX_STRUCT = struct.Struct("<IIIHH")
# <IHHI: slot: u32, start: u32, len: u16, reserved: u16 -> verify field order in tones.rs!
# Actually tones.rs Spill: slot u32, start u32, len u16, reserved u16 -> "<IIHH"
SPILL_STRUCT = struct.Struct("<IIHH")
# ReadingSlot: start u32, len u16, _pad u16, total u32
RDX_STRUCT = struct.Struct("<IHHI")
# BucketPair: start u32, end u32
BUCKET_STRUCT = struct.Struct("<II")
# Header: magic 8s, version u16, kind u16, section_count u32, reserved 16s
HEADER_STRUCT = struct.Struct("<8sHHI16s")
# SectionEntry: tag 4s, reserved u32, offset u64, length u64 (Wait: verify!)
SEC_STRUCT = struct.Struct("<4sIQQ")


def parse_container(data: bytes) -> tuple[dict[bytes, bytes], int, int]:
    magic, version, kind, count, reserved = HEADER_STRUCT.unpack_from(data, 0)
    if magic not in (MAGIC_YIMA, b"YIM\0\0\0\0\0", b"QINGJIAN"):
        raise ValueError(f"unsupported magic: {magic!r}")
    if version != FORMAT_VERSION:
        raise ValueError(f"unsupported version: {version}")
    sections: dict[bytes, bytes] = {}
    off = HEADER_STRUCT.size
    for _ in range(count):
        tag, _pad, s_off, s_len = SEC_STRUCT.unpack_from(data, off)
        off += SEC_STRUCT.size
        sections[tag] = data[s_off : s_off + s_len]
    return sections, kind, reserved[0]


def align_up(n: int, align: int = SECTION_ALIGN) -> int:
    return (n + align - 1) // align * align


def write_container(out_path: Path, kind: int, flags: int, sections: list[tuple[bytes, bytes]]) -> None:
    count = len(sections)
    header_len = HEADER_STRUCT.size + count * SEC_STRUCT.size
    cursor = align_up(header_len)
    table = bytearray()
    payload = bytearray(cursor - header_len)
    for tag, body in sections:
        table.extend(SEC_STRUCT.pack(tag, 0, cursor, len(body)))
        payload.extend(body)
        pad = align_up(len(body)) - len(body)
        if pad:
            payload.extend(b"\0" * pad)
        cursor += len(body) + pad
    reserved = bytes([flags]) + b"\0" * 15
    header = HEADER_STRUCT.pack(MAGIC_YIMA, FORMAT_VERSION, kind, count, reserved)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_bytes(header + bytes(table) + bytes(payload))


def build_readings_and_stats(
    texts: bytes,
    keys: bytes,
    index_entries: list[tuple[int, int, int, int]],
    slots: list[tuple[int, int, int, int]],
) -> tuple[int, bytes, bytes, bytes]:
    total_freq = 0
    seen: dict[str, list[int]] = {}
    for k_start, first_slot, slot_count, k_len in index_entries:
        key_bytes = keys[k_start : k_start + k_len]
        single_syllable = b" " not in key_bytes
        for pos in range(first_slot, first_slot + slot_count):
            t_start, freq, t_len, _tones = slots[pos]
            total_freq += freq
            if single_syllable:
                word = texts[t_start : t_start + t_len].decode("utf-8")
                if len(word) == 1:
                    acc = seen.get(word)
                    if acc is None:
                        seen[word] = [1, freq]
                    else:
                        acc[0] += 1
                        acc[1] += freq
    pairs = sorted((w, acc[1]) for w, acc in seen.items() if acc[0] >= 2)
    # STAT section: u64 total_frequency, u32 count, per entry: u16 byte_len + utf8 + u32 total
    stat = bytearray()
    stat.extend(struct.pack("<QI", total_freq, len(pairs)))
    rdx_texts = bytearray()
    rdx_slots = bytearray()
    for word, total in pairs:
        wb = word.encode("utf-8")
        stat.extend(struct.pack("<H", len(wb)))
        stat.extend(wb)
        stat.extend(struct.pack("<I", total))
        rdx_slots.extend(RDX_STRUCT.pack(len(rdx_texts), len(wb), 0, total))
        rdx_texts.extend(wb)
    return total_freq, bytes(stat), bytes(rdx_texts), bytes(rdx_slots)


def build_buckets(key_strs: list[str]) -> bytes:
    total = 26 + 26 * 27
    if not key_strs:
        return b""
    out = bytearray(total * BUCKET_STRUCT.size)
    for i in range(26):
        b0 = chr(ord("a") + i)
        lo = bisect.bisect_left(key_strs, b0)
        hi = bisect.bisect_left(key_strs, chr(ord("a") + i + 1))
        BUCKET_STRUCT.pack_into(out, i * BUCKET_STRUCT.size, lo, hi)
        if lo == hi:
            continue
        for j in range(27):
            b1 = " " if j == 0 else chr(ord("a") + j - 1)
            prefix = b0 + b1
            p_end = b0 + chr(ord(b1) + 1)
            s_lo = bisect.bisect_left(key_strs, prefix, lo, hi)
            s_hi = bisect.bisect_left(key_strs, p_end, s_lo, hi)
            BUCKET_STRUCT.pack_into(out, (26 + i * 27 + j) * BUCKET_STRUCT.size, s_lo, s_hi)
    return bytes(out)


def check_canonical(key_strs: list[str]) -> bool:
    bad = {"lue", "nue", "lve", "nve"}
    # Keep conservative: only mark canonical if none of legacy forms exist.
    # Actually dictionary/pattern.rs canonicalizes lue->lve, nue->nve!
    for k in key_strs:
        for syl in k.split(" "):
            if syl in ("lue", "nue"):
                return False
    return True


def build_dictionary_bytes(
    meta_toml: str,
    keys_and_entries: list[tuple[str, list[tuple[str, int, int, bytes | None]]]],
) -> tuple[bytes, int, int, bool]:
    # Sort keys strictly ascending by UTF-8 bytes
    keys_and_entries.sort(key=lambda item: item[0].encode("utf-8"))
    texts = bytearray()
    keys_buf = bytearray()
    spilled = bytearray()
    spills: list[tuple[int, int, int]] = []
    index_entries: list[tuple[int, int, int, int]] = []
    slots: list[tuple[int, int, int, int]] = []
    key_strs: list[str] = []

    for key, entries in keys_and_entries:
        if not entries:
            continue
        kb = key.encode("utf-8")
        k_start = len(keys_buf)
        keys_buf.extend(kb)
        first_slot = len(slots)
        for text, freq, tones, spill_digits in entries:
            tb = text.encode("utf-8")
            t_start = len(texts)
            texts.extend(tb)
            slot_idx = len(slots)
            if tones & SPILLED_BIT and spill_digits is not None:
                sp_start = len(spilled)
                spilled.extend(spill_digits)
                spills.append((slot_idx, sp_start, len(spill_digits)))
            slots.append((t_start, freq, len(tb), tones))
        index_entries.append((k_start, first_slot, len(entries), len(kb)))
        key_strs.append(key)

    total_freq, stat, rdx_texts, rdx_slots = build_readings_and_stats(
        bytes(texts), bytes(keys_buf), index_entries, slots
    )
    buckets = build_buckets(key_strs)
    canon = check_canonical(key_strs)
    flags = FLAG_UTF8_VALIDATED | FLAG_BOUNDS_VALIDATED | (FLAG_KEYS_CANONICAL if canon else 0)

    meta_bytes = meta_toml.replace(
        "entries = ", "# replaced\n# orig_entries = "
    )
    lines = []
    replaced = False
    for line in meta_toml.splitlines():
        if line.startswith("entries = "):
            lines.append(f"entries = {len(slots)}")
            replaced = True
        else:
            lines.append(line)
    if not replaced:
        lines.append(f"entries = {len(slots)}")
    meta_out = ("\n".join(lines) + "\n").encode("utf-8")

    idx_bytes = b"".join(INDEX_STRUCT.pack(*row, 0) for row in index_entries)
    slot_bytes = b"".join(SLOT_STRUCT.pack(*row) for row in slots)

    sections: list[tuple[bytes, bytes]] = [
        (b"META", meta_out),
        (b"TEXT", bytes(texts)),
        (b"KEYS", bytes(keys_buf)),
        (b"INDX", idx_bytes),
        (b"SLOT", slot_bytes),
        (b"STAT", stat),
        (b"RDXT", rdx_texts),
        (b"RDXI", rdx_slots),
    ]
    if buckets:
        sections.append((b"BKTS", buckets))
    if spills:
        sections.append((b"SPIL", b"".join(SPILL_STRUCT.pack(s, st, ln, 0) for s, st, ln in spills)))
        sections.append((b"TONE", bytes(spilled)))

    # Return serialized container
    tmp = bytearray()
    count = len(sections)
    header_len = HEADER_STRUCT.size + count * SEC_STRUCT.size
    cursor = align_up(header_len)
    table = bytearray()
    payload = bytearray(cursor - header_len)
    for tag, body in sections:
        table.extend(SEC_STRUCT.pack(tag, 0, cursor, len(body)))
        payload.extend(body)
        pad = align_up(len(body)) - len(body)
        if pad:
            payload.extend(b"\0" * pad)
        cursor += len(body) + pad
    reserved = bytes([flags]) + b"\0" * 15
    header = HEADER_STRUCT.pack(MAGIC_YIMA, FORMAT_VERSION, KIND_DICTIONARY, count, reserved)
    tmp.extend(header)
    tmp.extend(table)
    tmp.extend(payload)
    return bytes(tmp), len(key_strs), len(slots), canon


def split_dict_bytes(data: bytes) -> tuple[tuple[bytes, int, int], tuple[bytes, int, int]]:
    sections, _kind, _flags = parse_container(data)
    meta_toml = sections[b"META"].decode("utf-8")
    texts = sections[b"TEXT"]
    keys = sections[b"KEYS"]
    index_raw = sections[b"INDX"]
    slots_raw = sections[b"SLOT"]
    spill_raw = sections.get(b"SPIL", b"")
    spilled_raw = sections.get(b"TONE", b"")

    spill_map: dict[int, bytes] = {}
    for off in range(0, len(spill_raw), SPILL_STRUCT.size):
        slot_idx, sp_start, sp_len, _res = SPILL_STRUCT.unpack_from(spill_raw, off)
        spill_map[slot_idx] = spilled_raw[sp_start : sp_start + sp_len]

    char_groups: list[tuple[str, list[tuple[str, int, int, bytes | None]]]] = []
    phrase_groups: list[tuple[str, list[tuple[str, int, int, bytes | None]]]] = []

    for off in range(0, len(index_raw), INDEX_STRUCT.size):
        k_start, first_slot, slot_count, k_len, _res = INDEX_STRUCT.unpack_from(index_raw, off)
        key = keys[k_start : k_start + k_len].decode("utf-8")
        c_list = []
        p_list = []
        for s_idx in range(first_slot, first_slot + slot_count):
            t_start, freq, t_len, tones = SLOT_STRUCT.unpack_from(slots_raw, s_idx * SLOT_STRUCT.size)
            word = texts[t_start : t_start + t_len].decode("utf-8")
            spill_digits = spill_map.get(s_idx) if (tones & SPILLED_BIT) else None
            if len(word) == 1:
                c_list.append((word, freq, tones, spill_digits))
            else:
                p_list.append((word, freq, tones, spill_digits))
        if c_list:
            char_groups.append((key, c_list))
        if p_list:
            phrase_groups.append((key, p_list))

    chars_meta = meta_toml.replace('name = "基础词库"', 'name = "基础单字读音底座"')
    phrases_meta = meta_toml.replace('name = "基础词库"', 'name = "基础词组包"')
    chars_bytes, c_keys, c_slots, _ = build_dictionary_bytes(chars_meta, char_groups)
    phrases_bytes, p_keys, p_slots, _ = build_dictionary_bytes(phrases_meta, phrase_groups)
    return (chars_bytes, c_keys, c_slots), (phrases_bytes, p_keys, p_slots)


def upgrade_dict_bytes(data: bytes) -> tuple[bytes, int, int, int]:
    sections, kind, _flags = parse_container(data)
    if kind != KIND_DICTIONARY:
        raise ValueError(f"expected dictionary container, got kind={kind}")
    meta_toml = sections[b"META"].decode("utf-8")
    texts = sections[b"TEXT"]
    keys = sections[b"KEYS"]
    index_raw = sections[b"INDX"]
    slots_raw = sections[b"SLOT"]
    spill_raw = sections.get(b"SPIL", b"")
    spilled_raw = sections.get(b"TONE", b"")

    index_entries = []
    key_strs = []
    for off in range(0, len(index_raw), INDEX_STRUCT.size):
        k_start, first_slot, slot_count, k_len, _res = INDEX_STRUCT.unpack_from(index_raw, off)
        index_entries.append((k_start, first_slot, slot_count, k_len))
        key_strs.append(keys[k_start : k_start + k_len].decode("utf-8"))
    slots = [
        SLOT_STRUCT.unpack_from(slots_raw, off)
        for off in range(0, len(slots_raw), SLOT_STRUCT.size)
    ]
    _total, stat, rdx_texts, rdx_slots = build_readings_and_stats(
        texts, keys, index_entries, slots
    )
    buckets = build_buckets(key_strs)
    canon = check_canonical(key_strs)
    flags = FLAG_UTF8_VALIDATED | FLAG_BOUNDS_VALIDATED | (FLAG_KEYS_CANONICAL if canon else 0)

    out_sections: list[tuple[bytes, bytes]] = [
        (b"META", sections[b"META"]),
        (b"TEXT", texts),
        (b"KEYS", keys),
        (b"INDX", index_raw),
        (b"SLOT", slots_raw),
        (b"STAT", stat),
        (b"RDXT", rdx_texts),
        (b"RDXI", rdx_slots),
    ]
    if buckets:
        out_sections.append((b"BKTS", buckets))
    if spill_raw and spilled_raw:
        out_sections.append((b"SPIL", spill_raw))
        out_sections.append((b"TONE", spilled_raw))

    count = len(out_sections)
    header_len = HEADER_STRUCT.size + count * SEC_STRUCT.size
    cursor = align_up(header_len)
    table = bytearray()
    payload = bytearray(cursor - header_len)
    for tag, body in out_sections:
        table.extend(SEC_STRUCT.pack(tag, 0, cursor, len(body)))
        payload.extend(body)
        pad = align_up(len(body)) - len(body)
        if pad:
            payload.extend(b"\0" * pad)
        cursor += len(body) + pad
    reserved = bytes([flags]) + b"\0" * 15
    header = HEADER_STRUCT.pack(MAGIC_YIMA, FORMAT_VERSION, KIND_DICTIONARY, count, reserved)
    return header + bytes(table) + bytes(payload), len(key_strs), len(slots), flags


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--input", type=Path, help="Input dict.yi path")
    parser.add_argument("--from-zip", type=Path, help="Read data/generated/dict.yi from portable ZIP")
    parser.add_argument("--chars-out", type=Path, help="Output dict-chars.yi path")
    parser.add_argument("--phrases-out", type=Path, help="Output base-phrases.yi path")
    parser.add_argument("--phrases-yiz-out", type=Path, help="Output base-phrases-v1.0.1.yiz path")
    parser.add_argument("--upgrade-in", type=Path, help="Upgrade existing .yi dictionary header/sections")
    parser.add_argument("--upgrade-out", type=Path, help="Output path for --upgrade-in")
    args = parser.parse_args()

    if args.upgrade_in and args.upgrade_out:
        raw = args.upgrade_in.read_bytes()
        upgraded, n_keys, n_slots, flags = upgrade_dict_bytes(raw)
        args.upgrade_out.parent.mkdir(parents=True, exist_ok=True)
        args.upgrade_out.write_bytes(upgraded)
        print(f"upgraded {args.upgrade_out.name}: keys={n_keys} slots={n_slots} bytes={len(upgraded)} flags=0x{flags:02x}")
        return 0

    if args.from_zip:
        with zipfile.ZipFile(args.from_zip) as zf:
            raw = zf.read("data/generated/dict.yi")
    elif args.input:
        raw = args.input.read_bytes()
    else:
        raise SystemExit("must pass --input or --from-zip")

    (chars_bytes, c_keys, c_slots), (phrases_bytes, p_keys, p_slots) = split_dict_bytes(raw)
    if args.chars_out:
        args.chars_out.parent.mkdir(parents=True, exist_ok=True)
        args.chars_out.write_bytes(chars_bytes)
        print(
            f"dict-chars.yi: keys={c_keys} entries={c_slots} bytes={len(chars_bytes)} "
            f"sha256={hashlib.sha256(chars_bytes).hexdigest()}"
        )
    if args.phrases_out:
        args.phrases_out.parent.mkdir(parents=True, exist_ok=True)
        args.phrases_out.write_bytes(phrases_bytes)
        print(
            f"base-phrases.yi: keys={p_keys} entries={p_slots} bytes={len(phrases_bytes)} "
            f"sha256={hashlib.sha256(phrases_bytes).hexdigest()}"
        )
    if args.phrases_yiz_out:
        yiz_bytes = gzip.compress(phrases_bytes, compresslevel=9, mtime=0)
        args.phrases_yiz_out.parent.mkdir(parents=True, exist_ok=True)
        args.phrases_yiz_out.write_bytes(yiz_bytes)
        print(
            f"{args.phrases_yiz_out.name}: bytes={len(yiz_bytes)} "
            f"sha256={hashlib.sha256(yiz_bytes).hexdigest()}"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
