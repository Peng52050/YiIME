package app.yima.inputmethod.service.input

import android.content.res.Configuration
import android.view.KeyEvent

/**
 * 外接物理/蓝牙键盘检测与按键映射（`WBO.7`）：
 * 检测到实体键盘时自动收起软键盘，仅保留极简悬浮 `strip` 候选条；
 * 支持数字选词（1–9）、翻页（PageUp/PageDown/`[`/`]`）、中英切换（Ctrl+Space）、
 * 标点全半角切换（Shift+Space）、Tab/Shift+Tab 本地续写（`WBH.2`）与退格纠错自学习（`WBH.1`）。
 */
internal object HardwareKeyboard {
    /** 当前是否接入并展开了外接实体键盘。 */
    fun isActive(config: Configuration): Boolean =
        config.keyboard != Configuration.KEYBOARD_NOKEYS &&
            config.hardKeyboardHidden == Configuration.HARDKEYBOARDHIDDEN_NO

    /** 处理实体键盘按键；返回 true 表示已消费，false 交给系统默认处理。 */
    fun dispatch(
        keyCode: Int,
        event: KeyEvent,
        composer: Composer,
        onTogglePunctuation: () -> Unit,
        onPageShift: (Int) -> Unit,
    ): Boolean {
        if (event.action != KeyEvent.ACTION_DOWN) return false

        // Ctrl + Space：中/英模式切换
        if (keyCode == KeyEvent.KEYCODE_SPACE && event.isCtrlPressed) {
            composer.chooseLanguage(if (composer.chinese) Language.ENGLISH else Language.CHINESE)
            return true
        }
        // Shift + Space：标点全/半角切换
        if (keyCode == KeyEvent.KEYCODE_SPACE && event.isShiftPressed) {
            onTogglePunctuation()
            return true
        }

        // Tab / Shift + Tab：本地零延迟续写两级采纳（WBH.2）
        if (keyCode == KeyEvent.KEYCODE_TAB && composer.isComposing) {
            if (composer.acceptContinuation(firstWordOnly = event.isShiftPressed)) {
                return true
            }
        }

        if (composer.isComposing) {
            when (keyCode) {
                // 数字 1..9 选词
                in KeyEvent.KEYCODE_1..KeyEvent.KEYCODE_9 -> {
                    val idx = keyCode - KeyEvent.KEYCODE_1
                    composer.select(idx)
                    return true
                }
                KeyEvent.KEYCODE_PAGE_UP, KeyEvent.KEYCODE_LEFT_BRACKET -> {
                    onPageShift(-1)
                    return true
                }
                KeyEvent.KEYCODE_PAGE_DOWN, KeyEvent.KEYCODE_RIGHT_BRACKET -> {
                    onPageShift(1)
                    return true
                }
                KeyEvent.KEYCODE_SPACE -> {
                    composer.space()
                    return true
                }
                KeyEvent.KEYCODE_ENTER -> {
                    composer.commitRaw()
                    return true
                }
                KeyEvent.KEYCODE_ESCAPE -> {
                    composer.clear()
                    return true
                }
                KeyEvent.KEYCODE_DEL -> {
                    composer.onBackspaceKey(event.repeatCount > 0)
                    return true
                }
            }
        } else if (keyCode == KeyEvent.KEYCODE_DEL && event.repeatCount == 0) {
            // 不在组句时按实体退格：通知引擎记录擦除（WBH.1），不拦截系统删字
            composer.noteExternalBackspace()
            return false
        }

        return false
    }
}
