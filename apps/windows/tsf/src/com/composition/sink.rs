use std::rc::Rc;

use windows::Win32::UI::TextServices::{
    ITfComposition, ITfCompositionSink, ITfCompositionSink_Impl,
};
use windows::core::{Ref, Result, implement};

use super::Shared;
use crate::com::log::log;

/// 应用强行结束我们的组句（如点到别处）时框架回调。
/// 绑定创建时的 `comp_gen`，忽略旧组句迟到回调，避免误清当前活跃输入（`WBD.3`）。
#[implement(ITfCompositionSink)]
pub(super) struct CompositionSink {
    shared: Rc<Shared>,
    comp_gen: u64,
}

impl CompositionSink {
    pub(super) fn new(shared: Rc<Shared>, comp_gen: u64) -> Self {
        Self { shared, comp_gen }
    }
}

impl ITfCompositionSink_Impl for CompositionSink_Impl {
    fn OnCompositionTerminated(
        &self,
        _ecwrite: u32,
        _composition: Ref<ITfComposition>,
    ) -> Result<()> {
        log(&format!("组句被应用终止 comp_gen={}", self.comp_gen));
        self.shared.terminated_if_current(self.comp_gen);
        Ok(())
    }
}
