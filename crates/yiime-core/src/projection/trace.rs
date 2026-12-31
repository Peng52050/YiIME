//! 可选投影变换链路记录（默认不启用，调试/回放时零推测输出）。

/// 单条投影规则命中记录。
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectionStep {
    pub stage_id: String,
    pub rule_id: String,
    pub before: String,
    pub after: String,
    pub locked: bool,
    pub cost_delta: f32,
}

/// 一次音节投影的完整步骤轨迹。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectionTrace {
    pub steps: Vec<ProjectionStep>,
}

impl ProjectionTrace {
    pub fn record(&mut self, step: ProjectionStep) {
        self.steps.push(step);
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
}
