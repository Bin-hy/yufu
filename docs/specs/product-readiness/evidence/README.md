# 产品可用性验收证据

实施基线：`455d08bcf3f453b5cbb5a246ce1cc899ddf3ebcb`。开始时工作区只有尚未提交的 `docs/specs/product-readiness/` 四份已批准文档；未有实现修改。时间按 Asia/Shanghai 展示，机器记录使用带时区 ISO 8601。

状态：pending（未执行）、pass（实际通过）、fail（实际失败）、blocked（执行条件不满足）。历史记录不自动变为本次通过；三引擎、三平台及最终候选源码必须有对应记录。

`scripts/readiness.py run <check>` 仅运行内置本地检查，按次生成 `runs/<id>/record.json` 和脱敏 `output.log`。`verify` 核验指定证据或整个 runs 目录；附件哈希、源码摘要或测试数量不符均拒绝。`baseline` 只输出被允许源码的路径与摘要，不读取本地配置、签名私钥或环境秘密。`capabilities` 校验声明及证据引用。`rust-tests` 与 `unit` 默认单线程，可用 `YUFU_TEST_THREADS`（1-16）覆盖；安全预算按 2 秒实时 deadline 判定，并发挤压会误报 `DeadlineExceeded`。`rust-tests` 跳过浏览器验收测试，该测试作为 `rust-browser` 单独运行，避免并发容器造成的网络抖动。

浏览器验收的 Playwright 用例默认自动重试 1 次，以吸收跨引擎偶发的页面崩溃或连接重置；`COBOT_SSO_RETRIES=0` 关闭重试以复现问题，更高的值用于噪声更大的主机。失败时保留 trace，成功重试会在输出中标记 `flaky`。本地发布前执行 `just browser`（构建前端并跑完整三引擎验收），或执行 `just ci` 按 CI 顺序跑格式、静态检查、前端/Rust 测试、文档测试和浏览器验收。`rust-browser` 记录的 `test_count` 会同时汇总 Rust 结果行和 Playwright 的通过数，例如 30 表示 1 条 Rust 外壳测试与 29 条 Playwright 场景，不代表 Rust 测试有 30 条；`--exact` 会过滤掉 `mod` 目标中的其余用例。

只收集虚构 fixture 的输出。不得上传未经脱敏的浏览器 trace、截图、认证请求或配置文件。自动脱敏是附加防线，不能代替关闭秘密请求录制。最终报告见上一级 verification.md；本目录的存在不表示验收完成。
