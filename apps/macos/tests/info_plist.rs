//! 守住三个 macOS 应用包 `Info.plist` 的关键契约：可执行文件名、Caps Lock 切换声明、本地化与 IMK 类名。

use std::path::Path;

use plist::{Dictionary, Value};

fn load_dict(rel: &str) -> Dictionary {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    Value::from_file(&path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()))
        .into_dictionary()
        .unwrap_or_else(|| panic!("{} root must be a plist dictionary", path.display()))
}

fn string<'a>(dict: &'a Dictionary, key: &str) -> &'a str {
    dict.get(key)
        .and_then(Value::as_string)
        .unwrap_or_else(|| panic!("missing string key {key}"))
}

fn boolean(dict: &Dictionary, key: &str) -> bool {
    dict.get(key)
        .and_then(Value::as_boolean)
        .unwrap_or_else(|| panic!("missing boolean key {key}"))
}

fn repertoire(dict: &Dictionary, key: &str) -> Vec<String> {
    dict.get(key)
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("missing array key {key}"))
        .iter()
        .filter_map(Value::as_string)
        .map(str::to_owned)
        .collect()
}

#[test]
fn macos_ime_info_plist_matches_binary_and_caps_lock_contract() {
    let plist = load_dict("Info.plist");
    assert_eq!(string(&plist, "CFBundleExecutable"), "yiime-macos");
    let bundle_id = string(&plist, "CFBundleIdentifier");
    assert_eq!(bundle_id, "app.yima.inputmethod");
    assert_eq!(
        string(&plist, "InputMethodConnectionName"),
        format!("{bundle_id}_Connection")
    );
    assert_eq!(
        string(&plist, "InputMethodServerControllerClass"),
        "YimaInputController"
    );
    assert_eq!(
        string(&plist, "InputMethodServerDelegateClass"),
        "YimaInputController"
    );
    assert!(boolean(&plist, "LSUIElement"));
    assert!(boolean(&plist, "LSHasLocalizedDisplayName"));
    assert!(
        plist.get("LSBackgroundOnly").is_none(),
        "LSBackgroundOnly prevents preferences and alert dialogs from receiving keyboard focus"
    );

    // 顶层与模式级都必须声明 TICapsLockLanguageSwitchCapable，且字符集不含 Latn
    assert!(boolean(&plist, "TICapsLockLanguageSwitchCapable"));
    let top_repertoire = repertoire(&plist, "tsInputMethodCharacterRepertoireKey");
    assert_eq!(top_repertoire, vec!["Hans"]);

    let modes = plist
        .get("ComponentInputModeDict")
        .and_then(Value::as_dictionary)
        .and_then(|d| d.get("tsInputModeListKey"))
        .and_then(Value::as_dictionary)
        .expect("ComponentInputModeDict.tsInputModeListKey");
    let hans = modes
        .get("app.yima.inputmethod.Hans")
        .and_then(Value::as_dictionary)
        .expect("app.yima.inputmethod.Hans mode");
    assert!(boolean(hans, "TICapsLockLanguageSwitchCapable"));
    assert_eq!(
        repertoire(hans, "tsInputModeCharacterRepertoireKey"),
        vec!["Hans"]
    );
    assert_eq!(string(hans, "tsInputModeScriptKey"), "smSimpChinese");
}

#[test]
fn settings_and_clipboard_info_plists_match_binary_names() {
    let settings = load_dict("../settings/macos/Info.plist");
    assert_eq!(string(&settings, "CFBundleExecutable"), "yiime-settings");
    assert_eq!(string(&settings, "CFBundleIdentifier"), "app.yima.settings");

    let clipboard = load_dict("../clipboard/macos/Info.plist");
    assert_eq!(string(&clipboard, "CFBundleExecutable"), "yiime-clipboard");
    assert_eq!(
        string(&clipboard, "CFBundleIdentifier"),
        "app.yima.clipboard"
    );
    assert!(boolean(&clipboard, "LSUIElement"));
}
