# 端侧预测模型自研重训配方实验规范（`WBN.5`｜净室设计）

> **许可证红线（强制）**：仅复刻公开论文/README 中的**训练配方与数学口径**，**严禁**复制、下载、蒸馏或混入任何 `CC BY-NC-SA 4.0`（如 `predictive-text`）的模型权重、词表文件或语料。  
> **执行边界**：本仓库仅交付实验规范与词表无关的字符串级 Top-K 评测骨架；**完整权重训练需要外部合规语料与独立 GPU 算力**。

## 1. 配方核心参数

| 参数 | 目标值 | 设计动机 |
| :--- | :--- | :--- |
| 词表形态 | `14,000` 整词词表（+ 特殊符号 `<pad>`, `<unk>`, `<bos>`, `<eos>`） | 避免子词切分在中文输入预测中碎裂整词语义 |
| 末尾位置加权 | `last_pos_weight = 6.0`（二次方坡度） | 输入法补全核心关注序列末尾下一词预测精度 |
| 标点损失阻尼 | `punct_loss_weight = 0.1` | 抑制高频标点主导梯度，将容量留给实词预测 |
| 语料配比 | `85%` 书面语 + `15%` 口语对话 | 兼顾长句书面流畅度与聊天短句自然度 |
| 评测口径 | 词表无关的字符串级 `Top-1 / Top-3 / Top-5` | 允许不同分词/词表版本在同一测试集上公平对比 |

## 2. 位置与标点加权公式

对长度为 `L`（`L >= 1`）的训练样本，第 `i` 个目标位置（`0 <= i < L`）的基础权重定义为二次方坡度：

```text
if L == 1:
    pos_weight(0) = last_pos_weight
else:
    t = i / (L - 1)
    pos_weight(i) = 1.0 + (last_pos_weight - 1.0) * (t * t)
```

若该目标 token 属于标点集合，则叠加阻尼系数：

```text
final_weight(i) = pos_weight(i) * (punct_loss_weight if is_punct(i) else 1.0)
```

批次损失为加权交叉熵均值：`sum(final_weight_i * ce_i) / sum(final_weight_i)`。

## 3. 字符串级 Top-K 评测协议

不同词表的 `perplexity` / token-ID 准确率不可横比，因此统一采用字符串级指标：

- 对每条样本 `(context, gold_target)`，模型返回按置信度降序排列的候选字符串列表 `predictions`。
- 归一化：去首尾空白；可选忽略 CJK/ASCII 标点差异（`--ignore-punct`）。
- 若归一化后的 `gold_target` 出现在前 `k` 个去重候选中，则 `Top-k` 命中计 `1`，否则计 `0`。
- 单调性不变量：`Top-1 <= Top-3 <= Top-5`。

## 4. 合规语料与算力要求（外部准备）

- **语料来源**：仅允许自建、公有领域或商业友好许可（如 MIT / Apache-2.0 / CC0 / CC-BY-4.0）的书面与对话语料；严禁引入 `CC BY-NC-SA` 数据。
- **训练验收**：产出权重前需完成去重、隐私脱敏、验证集隔离、许可台账登记及本脚本的 `--predictions` 字符串级评测对比。

## 5. 本地骨架自检

```bash
python scripts/eval_predict_recipe.py --dry-run
python -m unittest scripts/test_eval_predict_recipe.py
```
