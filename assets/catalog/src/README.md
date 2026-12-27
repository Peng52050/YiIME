# Clean-Room Single-Source Catalog (`assets/catalog/src/`)

Each downloadable or bundled asset is described by a single YAML file at:

```text
assets/catalog/src/<domain>/<id>.yaml
```

Schema: [../schema/catalog-entry.schema.json](../schema/catalog-entry.schema.json).

All files in this directory are derived strictly from YiIME's own release metadata
(`assets/catalog/*/index.json` and `tools/release/dicts.lock`). No third-party
`CC BY-NC-SA` catalog indexes are copied or imported.

## Common Commands

```bash
python scripts/catalog_market.py validate
python scripts/catalog_market.py build --platform windows --out target-tmp/index.json
python scripts/catalog_market.py check-dicts-lock
python scripts/catalog_market.py verify-file assets/catalog/src/dicts/base.yaml <path-to-file>
```

## Convergence Note

`WBM.8` documents the migration from the dual-source legacy layout
(`tools/release/dicts.lock` `.qjz` vs `assets/catalog/dicts/index.json` `.yiz`)
to this single-source schema; see [docs/design/catalog-single-source.md](../../../docs/design/catalog-single-source.md).
