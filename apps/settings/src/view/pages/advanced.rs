//! 「高级」页：配置文件与数据目录、设置的导入导出，日志，输入日志。

use bamboo_slip::taffy::{FlexDirection, NodeId, Style};
use bamboo_slip::{
    Button, Checkbox, RenderError, SettingRow, TextField, Ui, Visual, group, paragraph,
    section_title,
};
use yiime_download::webdav::WebDavAction;
use yiime_platform::LogLevel;

use crate::i18n::{tr, tr_args};
use crate::message::{FieldId, Message};
use crate::system::action::Action;
use crate::view::Page;
use crate::view::parts::actions::{actions, with_notice};
use crate::view::parts::controls::{choice, dropdown, switch, toggle_info};
use crate::view::parts::dual_pane::{badge_wrap, finish_dual, note_box, side_card, status_row};

pub fn advanced(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let mut out = Vec::new();

    let buttons = actions(
        ui,
        page,
        &[
            (tr("advanced.open_in_editor"), Action::OpenConfig),
            (tr("advanced.open_data_dir"), Action::OpenDataDir),
        ],
    )?;
    let row = SettingRow::new(tr("advanced.config_file"))
        .control(buttons)
        .build(ui, theme)?;
    let import = Button::new(tr("advanced.import")).build(
        ui,
        theme,
        "import-config",
        Message::ImportConfig,
    )?;
    let export = Button::new(tr("advanced.export")).build(
        ui,
        theme,
        "export-config",
        Message::ExportConfig,
    )?;
    let transfer = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: bamboo_slip::taffy::FlexWrap::Wrap,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[import, export],
    )?;
    let layer_core = Checkbox::new(
        page.settings.backup_layers[0],
        tr("advanced.backup_layer_core"),
    )
    .build(
        ui,
        theme,
        "backup-layer-core",
        Message::ToggleBackupLayer(0),
    )?;
    let layer_personal = Checkbox::new(
        page.settings.backup_layers[1],
        tr("advanced.backup_layer_personal"),
    )
    .build(
        ui,
        theme,
        "backup-layer-personal",
        Message::ToggleBackupLayer(1),
    )?;
    let layer_resources = Checkbox::new(
        page.settings.backup_layers[2],
        tr("advanced.backup_layer_resources"),
    )
    .build(
        ui,
        theme,
        "backup-layer-resources",
        Message::ToggleBackupLayer(2),
    )?;
    let env_note = paragraph(
        ui,
        theme,
        tr("advanced.backup_env_excluded"),
        Some(theme.colors.secondary),
    )?;
    let layers_group = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(6.0),
            ..Style::default()
        },
        Visual::Group,
        &[layer_core, layer_personal, layer_resources, env_note],
    )?;
    let transfer = with_notice(
        ui,
        page,
        SettingRow::new(tr("advanced.transfer"))
            .detail(tr("advanced.transfer_info"))
            .info(tr("advanced.transfer_info"))
            .stacked()
            .control(transfer)
            .below(layers_group),
        "config-transfer",
    )?;
    let snap_now = Button::new(tr("advanced.backup_snapshot_now")).build(
        ui,
        theme,
        "create-backup-snapshot",
        Message::CreateBackupSnapshot,
    )?;
    let snap_restore = Button::new(tr("advanced.backup_snapshot_restore"))
        .disabled(page.settings.backup_snapshots.is_empty())
        .build(
            ui,
            theme,
            "restore-backup-snapshot",
            Message::RestoreBackupSnapshot,
        )?;
    let snap_labels: Vec<String> = if page.settings.backup_snapshots.is_empty() {
        vec![tr("advanced.backup_snapshot_empty").to_owned()]
    } else {
        page.settings
            .backup_snapshots
            .iter()
            .map(|s| s.label.clone())
            .collect()
    };
    let snap_refs: Vec<&str> = snap_labels.iter().map(String::as_str).collect();
    let snap_idx = page
        .settings
        .backup_selected
        .min(snap_refs.len().saturating_sub(1));
    let snap_select = dropdown(
        ui,
        page,
        "backup-snapshot",
        (&snap_refs, snap_idx),
        page.settings.backup_snapshots.is_empty(),
        Message::SelectBackupSnapshot,
    )?;
    let snap_controls = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: bamboo_slip::taffy::FlexWrap::Wrap,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[snap_now, snap_select, snap_restore],
    )?;
    let snapshots_row = SettingRow::new(tr("advanced.backup_snapshot_select"))
        .stacked()
        .control(snap_controls)
        .build(ui, theme)?;
    let (sub_tab, sub_bar) = crate::view::content::page_subtabs(
        ui,
        page,
        crate::page_id::PageId::Advanced,
        "advanced-tab",
        &["配置与备份", "WebDAV 同步", "服务与日志"],
    )?;
    let show_all = sub_bar.is_none();
    if show_all || sub_tab == 0 {
        out.push(section_title(ui, theme, tr("advanced.section_config"))?);
        out.push(group(ui, theme, &[row, transfer, snapshots_row])?);
    }

    // WebDAV 云同步（设定 + 短语 + 自造词 + 手动排序 + 符号表；密码独立存本地 .env）
    let webdav = &page.settings.config.webdav;
    let has_pwd = page.settings.has_webdav_password;
    let busy = page.settings.webdav.running();
    let dav_url = webdav_field(
        ui,
        page,
        FieldId::WebDavUrl,
        tr("advanced.webdav_url"),
        Some(tr("advanced.webdav_url_info")),
        "https://dav.jianguoyun.com/dav/yima/",
    )?;
    let dav_user = webdav_field(
        ui,
        page,
        FieldId::WebDavUsername,
        tr("advanced.webdav_username"),
        None,
        tr("advanced.webdav_username_ph"),
    )?;
    let dav_pass = webdav_field(
        ui,
        page,
        FieldId::WebDavPassword,
        tr("advanced.webdav_password"),
        Some(tr("advanced.webdav_password_info")),
        if has_pwd {
            tr("advanced.webdav_password_saved")
        } else {
            tr("advanced.webdav_password_prompt")
        },
    )?;
    let dav_auto = toggle_info(
        ui,
        page,
        tr("advanced.webdav_auto_sync"),
        Some(tr("advanced.webdav_auto_sync_info")),
        ("webdav", "auto_sync"),
        webdav.auto_sync,
        false,
    )?;
    let dav_interval_mins = webdav.effective_interval_minutes().min(240);
    let dav_interval_label = tr_args(
        "advanced.webdav_interval_mins",
        &[("n", &dav_interval_mins)],
    );
    let dav_interval = SettingRow::new(tr("advanced.webdav_interval"))
        .info(tr("advanced.webdav_interval_info"))
        .control(
            bamboo_slip::Stepper::new(&dav_interval_label)
                .limits(dav_interval_mins > 5, dav_interval_mins < 240)
                .disabled(!webdav.auto_sync || busy)
                .build(
                    ui,
                    theme,
                    "webdav-interval",
                    Message::set(
                        "webdav",
                        "interval_minutes",
                        dav_interval_mins.saturating_sub(5).max(5) as i64,
                    ),
                    Message::set(
                        "webdav",
                        "interval_minutes",
                        (dav_interval_mins + 5).min(240) as i64,
                    ),
                )?,
        )
        .build(ui, theme)?;
    let dav_words = toggle_info(
        ui,
        page,
        tr("advanced.sync_user_words"),
        None,
        ("webdav", "sync_user_words"),
        webdav.sync_user_words,
        busy,
    )?;
    let dav_frequency = toggle_info(
        ui,
        page,
        tr("advanced.sync_frequency"),
        None,
        ("webdav", "sync_frequency"),
        webdav.sync_frequency,
        busy,
    )?;
    let dav_scenes = toggle_info(
        ui,
        page,
        tr("advanced.sync_scenes"),
        None,
        ("webdav", "sync_scenes"),
        webdav.sync_scenes,
        busy,
    )?;
    let btn_test = Button::new(tr("advanced.webdav_test"))
        .disabled(busy)
        .build(
            ui,
            theme,
            "webdav-test",
            Message::WebDav(WebDavAction::Test),
        )?;
    let btn_upload = Button::new(tr("advanced.webdav_upload"))
        .disabled(busy)
        .build(
            ui,
            theme,
            "webdav-upload",
            Message::WebDav(WebDavAction::Upload),
        )?;
    let btn_pull = Button::new(tr("advanced.webdav_pull"))
        .disabled(busy)
        .build(
            ui,
            theme,
            "webdav-pull",
            Message::WebDav(WebDavAction::Pull),
        )?;
    let btn_sync = Button::new(tr("advanced.webdav_sync"))
        .primary()
        .disabled(busy)
        .build(
            ui,
            theme,
            "webdav-sync",
            Message::WebDav(WebDavAction::Sync),
        )?;
    let btn_clear =
        crate::view::parts::actions::clear_button(ui, page, crate::message::ClearTarget::WebDav)?;
    let dav_btns = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: bamboo_slip::taffy::FlexWrap::Wrap,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[btn_test, btn_upload, btn_pull, btn_sync, btn_clear],
    )?;
    let dav_actions = with_notice(
        ui,
        page,
        SettingRow::new(tr("advanced.webdav_actions"))
            .info(tr("advanced.webdav_actions_info"))
            .control(dav_btns),
        "webdav",
    )?;
    if show_all || sub_tab == 1 {
        out.push(section_title(ui, theme, tr("advanced.webdav_section"))?);
        out.push(group(
            ui,
            theme,
            &[
                dav_url,
                dav_user,
                dav_pass,
                dav_auto,
                dav_interval,
                dav_words,
                dav_frequency,
                dav_scenes,
                dav_actions,
            ],
        )?);
    }

    let logs_on = !general.log_level.is_off();
    let log_switch_row = SettingRow::new("生成日志文件（logs）")
        .info("关闭后不创建 logs/ 目录、不写入任何运行日志（YiIMEServer / YiIMEConfig / yiime_tsf.dll 全部生效）；需要排查故障时再开启。")
        .control(switch(page, logs_on).build(
            ui,
            theme,
            "logs-enabled-switch",
            Message::set("general", "log_level", if logs_on { "off" } else { "info" }),
        )?)
        .build(ui, theme)?;
    let log_level_control = choice(
        ui,
        page,
        "verbose-log",
        &LogLevel::ALL,
        general.log_level,
        LogLevel::label,
        |level| Message::set("general", "log_level", level.key()),
    )?;
    let buttons = actions(
        ui,
        page,
        &[
            (tr("advanced.open_log_dir"), Action::OpenLogDir),
            (tr("advanced.export_logs"), Action::ExportLogs),
        ],
    )?;
    let rows = vec![
        log_switch_row,
        SettingRow::new(tr("advanced.verbose_log"))
            .info(tr("advanced.verbose_log_info"))
            .control(log_level_control)
            .build(ui, theme)?,
        with_notice(
            ui,
            page,
            SettingRow::new(tr("advanced.log_files")).control(buttons),
            "logs",
        )?,
    ];
    if show_all || sub_tab == 2 {
        out.push(section_title(ui, theme, tr("advanced.section_logs"))?);
        out.push(group(ui, theme, &rows)?);
    }

    let armed = page.settings.armed == Some(Action::ClearInputLog);
    let mut clear = Button::new(if armed {
        tr("advanced.clear_confirm")
    } else {
        tr("advanced.clear")
    });
    if armed {
        clear = clear.primary();
    }
    let clear = clear.build(
        ui,
        theme,
        "clear-input-log",
        Message::Run(Action::ClearInputLog),
    )?;
    let rows = vec![
        toggle_info(
            ui,
            page,
            tr("advanced.input_log"),
            Some(tr("advanced.input_log_info")),
            ("general", "input_log"),
            general.input_log,
            false,
        )?,
        with_notice(
            ui,
            page,
            SettingRow::new(tr("advanced.clear_input_log")).control(clear),
            "input-log",
        )?,
    ];
    if show_all || sub_tab == 2 {
        out.push(section_title(ui, theme, tr("advanced.section_input_log"))?);
        out.push(group(ui, theme, &rows)?);
    }

    if cfg!(windows) && yiime_platform::dirs::portable_root().is_some() {
        let portable_buttons = actions(
            ui,
            page,
            &[
                (tr("advanced.start_server"), Action::StartPortableServer),
                (tr("advanced.register_portable"), Action::RegisterPortable),
                (
                    tr("advanced.unregister_portable"),
                    Action::UnregisterPortable,
                ),
            ],
        )?;
        let portable_row = with_notice(
            ui,
            page,
            SettingRow::new(tr("advanced.portable_service"))
                .info(tr("advanced.portable_service_info"))
                .control(portable_buttons),
            "portable",
        )?;
        out.push(section_title(ui, theme, tr("advanced.section_portable"))?);
        out.push(group(ui, theme, &[portable_row])?);
    }
    let plugin_buttons = actions(ui, page, &[("导入 plugin.toml", Action::ImportPluginPack)])?;
    let plugin_row = with_notice(
        ui,
        page,
        SettingRow::new("纯数据插件包（plugin.toml）")
            .info(&format!(
                "Plugin Sandbox Protocol v{} (idle reclaim 10m, zero-text stats)",
                yiime_plugin_host::PLUGIN_PROTOCOL_VERSION
            ))
            .control(plugin_buttons),
        "plugin-pack",
    )?;
    out.push(group(ui, theme, &[plugin_row])?);

    let snap_count = page.settings.backup_snapshots.len();
    let latest_snap = page
        .settings
        .backup_snapshots
        .first()
        .map_or("暂无快照".to_owned(), |s| s.label.clone());
    let webdav_state = if webdav.url.trim().is_empty() {
        "未配置"
    } else if webdav.auto_sync {
        "自动同步已开"
    } else {
        "已配置（手动）"
    };
    let dirty_count = page.settings.dirty_deploy.len();
    let dirty_line = if dirty_count == 0 {
        "无需部署".to_owned()
    } else {
        format!("{dirty_count} 项待应用")
    };
    let advanced_body = vec![
        status_row(
            ui,
            page,
            "配置快照",
            &format!("{snap_count} 个"),
            snap_count > 0,
        )?,
        status_row(ui, page, "最近快照", &latest_snap, false)?,
        status_row(
            ui,
            page,
            "WebDAV 同步",
            webdav_state,
            !webdav.url.trim().is_empty(),
        )?,
        status_row(
            ui,
            page,
            "WebDAV 密码",
            if has_pwd {
                "已保存（已隐藏）"
            } else {
                "未设置"
            },
            has_pwd,
        )?,
        status_row(
            ui,
            page,
            tr("advanced.verbose_log"),
            general.log_level.label(),
            logs_on,
        )?,
        status_row(
            ui,
            page,
            tr("advanced.input_log"),
            if general.input_log { "开" } else { "关" },
            false,
        )?,
        status_row(ui, page, "配置变更部署", &dirty_line, dirty_count > 0)?,
        badge_wrap(
            ui,
            page,
            &[
                (
                    if page.settings.backup_layers[0] {
                        "含核心配置"
                    } else {
                        "跳过核心配置"
                    },
                    page.settings.backup_layers[0],
                ),
                (
                    if page.settings.backup_layers[1] {
                        "含个人数据"
                    } else {
                        "跳过个人数据"
                    },
                    page.settings.backup_layers[1],
                ),
                (
                    if page.settings.backup_layers[2] {
                        "含资源文件"
                    } else {
                        "跳过资源文件"
                    },
                    page.settings.backup_layers[2],
                ),
            ],
        )?,
        note_box(
            ui,
            page,
            if dirty_count == 0 {
                "当前配置已与运行态一致；导出备份默认排除本地 .env 密钥文件。"
            } else {
                "检测到尚未部署到运行态的方案/配置变更，请按提示完成同步或重启便携服务。"
            },
        )?,
    ];
    let right = vec![side_card(
        ui,
        page,
        "备份与服务状态",
        Some(if logs_on {
            "日志开启"
        } else {
            "静默模式"
        }),
        &advanced_body,
    )?];
    let dual = finish_dual(ui, page, out, right)?;
    if let Some(bar) = sub_bar {
        let tip = crate::view::cq::tip_footer(
            ui,
            page,
            "备份恢复、WebDAV 同步与服务日志均独立分组；密码仅本地安全保存。",
        )?;
        let mut res = Vec::with_capacity(dual.len() + 2);
        res.push(bar);
        res.extend(dual);
        res.push(tip);
        Ok(res)
    } else {
        Ok(dual)
    }
}

fn webdav_field(
    ui: &mut Ui<Message>,
    page: &Page,
    id: FieldId,
    title: &str,
    info: Option<&str>,
    placeholder: &str,
) -> Result<NodeId, RenderError> {
    let Some(edit) = page.settings.fields.get(&id) else {
        return SettingRow::new(title).build(ui, &page.theme);
    };
    let input = TextField::new(edit)
        .placeholder(placeholder)
        .secret(id == FieldId::WebDavPassword)
        .width(260.0)
        .build(
            ui,
            &page.theme,
            ("field", id),
            move |edit| Message::Edit(id, edit),
            Some(Message::Commit(id)),
            Some(Message::Cancel(id)),
        )?;
    let mut row = SettingRow::new(title).control(input);
    if let Some(info) = info {
        row = row.info(info);
    }
    row.build(ui, &page.theme)
}
