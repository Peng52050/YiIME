//! 数据文件位置：只读数据在 `.app/Contents/Resources/`，用户数据在 `~/Library/Application Support/Yima/`，按 [`UserDirs`] 分类。

use std::path::PathBuf;

use objc2_foundation::NSBundle;
use yiime_platform::UserDirs;

use crate::error::HostError;

/// 主 bundle 的 Resources 目录。
pub fn resources_dir() -> Result<PathBuf, HostError> {
    NSBundle::mainBundle()
        .resourcePath()
        .map(|p| PathBuf::from(p.to_string()))
        .ok_or(HostError::NoResources)
}

/// 某个资源文件的完整路径，不存在时报错而不是等到读取时才炸。
pub fn resource(name: &str) -> Result<PathBuf, HostError> {
    let path = resources_dir()?.join(name);
    yiime_platform::resources::find_compatible_file(&path).ok_or(HostError::MissingResource(path))
}

/// 随包的领域词库目录：`.app/Contents/Resources/dicts/`；包里没有就是 `None`。
pub fn bundled_dicts_dir() -> Option<PathBuf> {
    let dir = resources_dir().ok()?.join("dicts");
    dir.is_dir().then_some(dir)
}

/// 随包的辅码码表目录：`.app/Contents/Resources/codes/`；包里没有就是 `None`。
pub fn bundled_codes_dir() -> Option<PathBuf> {
    let dir = resources_dir().ok()?.join("codes");
    dir.is_dir().then_some(dir)
}

/// 随包的形码方案目录 `Resources/schemes/`；包里没有是 `None`。用户方案由
/// [`yiime_platform::code_schemes`] 在用户数据目录里找。
pub fn bundled_schemes_dir() -> Option<PathBuf> {
    let dir = resources_dir()
        .ok()?
        .join(yiime_platform::code_schemes::DIR);
    dir.is_dir().then_some(dir)
}

/// 随包的反查词典目录 `Resources/reverse/`；包里没有是 `None`。
pub fn bundled_reverse_dir() -> Option<PathBuf> {
    let dir = resources_dir().ok()?.join("reverse");
    dir.is_dir().then_some(dir)
}

/// 用户手放模型目录 `~/Library/Application Support/Yima/models`。
pub fn user_models_dir() -> Option<PathBuf> {
    user_data_dir().map(|dir| dir.join("models"))
}

/// 设置页下载的模型目录 `~/Library/Application Support/Yima/downloads/models`。
pub fn downloaded_models_dir() -> Option<PathBuf> {
    user_dirs().map(|dirs| dirs.models())
}

/// 随包模型目录 `Yima.app/Contents/Resources/models`。
pub fn bundled_models_dir() -> Option<PathBuf> {
    let dir = resources_dir().ok()?.join("models");
    dir.is_dir().then_some(dir)
}

/// 配置文件：`~/Library/Application Support/Yima/config.toml`。
pub fn config_file() -> Option<PathBuf> {
    user_data_dir().map(|dir| dir.join("config.toml"))
}

/// 用户数据目录的根，不存在则创建。
pub fn user_data_dir() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support/Yima");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// 用户数据的分类布局（下载与缓存也在同一个根下）。
pub fn user_dirs() -> Option<UserDirs> {
    user_data_dir().map(UserDirs::at)
}

/// 用户自己做的形码方案（`schemes/`）与导入的五笔词库（`code_dicts/`）的上一级 `custom/`。
pub fn custom_dir() -> Option<PathBuf> {
    user_dirs().map(|dirs| dirs.custom())
}

/// 用户主题目录 `custom/themes/`，一个主题一个子目录（`<id>/theme.json`），不存在则创建。
pub fn themes_dir() -> Option<PathBuf> {
    existing(user_dirs()?.themes())
}

/// 导入的附加词库 `custom/dicts/`，不存在则创建。
pub fn dicts_dir() -> Option<PathBuf> {
    existing(user_dirs()?.custom_dicts())
}

/// 设置里下载的附加词库 `downloads/dicts/`，不存在则创建。
pub fn downloaded_dicts_dir() -> Option<PathBuf> {
    existing(user_dirs()?.downloaded_dicts())
}

/// 导入的辅码码表 `custom/codes/`，不存在则创建。
pub fn codes_dir() -> Option<PathBuf> {
    existing(user_dirs()?.code_tables())
}

fn existing(dir: PathBuf) -> Option<PathBuf> {
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// 知意 / 微擎选词模型目录（`user/models > downloads/models > Resources/models`）。
pub fn zhiyi_model_dir(model: &yiime_platform::LocalModelConfig) -> Option<PathBuf> {
    [
        user_models_dir(),
        downloaded_models_dir(),
        bundled_models_dir(),
    ]
    .into_iter()
    .flatten()
    .map(|base| model.zhiyi_dir(&base))
    .find(|dir| {
        dir.join("model.safetensors").is_file() || dir.join("sentence-model.safetensors").is_file()
    })
}

/// 含章·通变（P2C，带噪拼音 → 汉字）：三级目录解析。
pub fn p2c_model_path() -> Option<PathBuf> {
    [
        user_models_dir(),
        downloaded_models_dir(),
        bundled_models_dir(),
    ]
    .into_iter()
    .flatten()
    .find_map(|base| yiime_neural::find_model(&base.join("hanzhang-tongbian")))
}
