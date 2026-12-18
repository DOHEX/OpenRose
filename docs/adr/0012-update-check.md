# 0012 应用内检查更新

OpenRose 没有应用商店渠道，用户只能自己去 GitHub Releases 看有没有新版本。发版分三个渠道：正式版 `0.3.0`（tag `v0.3.0`）、测试版 `0.3.0-beta.N`（tag `v0.3.0-beta.N`，GitHub 预发布）、每日构建（固定 tag `nightly` 上滚动更新的预发布，版本 `<version>-dev.<count>+g<hash>`，写在 release 的标题里）。

决定：

- **放在 TSX**（`app/src/update.ts`、`app/src/version.ts`），不放 Rust 核心。检查更新和耳机会话无关，只是一个 HTTPS GET 加界面；NSH 的 `fetch` 按 `nsh.json` 的 `capabilities.network` 授权，这里只授权 `GET api.github.com/repos/DOHEX/OpenRose/releases*`，应用的 TSX 碰不到别的地址。nshm 不用为此引入 HTTP 客户端。CLI 不检查更新。
- **数据源**是 GitHub Releases API（`/repos/DOHEX/OpenRose/releases?per_page=30`），不带凭据；草稿跳过。当前版本是 `appInfo().version`，即 `app/nsh.json` 的 `version`。NSH 自带的 `nsh-updater` 要求签名的 `latest.json` 清单、只看正式版，发版流程没有产出它，所以不用。
- **只提示，不安装**：有新版本时，设备页顶部出现提示（`查看` 打开 release 页面，`稍后` 对这个版本不再提示），设置页"更新"卡片一直显示。下载和安装由用户自己完成。
- **默认只看正式版**，设置里可以改成测试版（正式版 + 测试版）或每日构建（三者都看）。
- **启动时检查，每天最多一次**，上次成功检查的时间记在 `Storage`；用户可以关掉自动检查，关掉后不再联网，仍可手动检查。切换渠道时立刻重新检查一次。
- **版本只在同一渠道内比较**：同一渠道按 semver（`beta.N`、`dev.N` 比 N），构建元数据（`+g<hash>`）忽略。跨渠道只比核心版本号，另外正式版高于同一核心版本的任何预发布。semver 把 `dev` 排在 `beta` 后面，`0.3.0-dev.5` 和 `0.3.0-beta.1` 谁先谁后说不清，所以不比。代价是：装着 `0.3.0` 正式版、关注每日构建的用户，要等 `nsh.json` 升到下一个版本号后才会收到每日构建的提示。
- **多个渠道都有更新时**，提示其中发布时间最晚的一个。
- release 的 tag、`prerelease` 标记、页面地址（必须在 `github.com/DOHEX/OpenRose/releases/` 下）三者不一致的条目一律忽略；`nightly` 的版本号从标题里取，标题没有时从正文里取，都没有就忽略。每日构建流程需要把版本号写进 release 标题。
