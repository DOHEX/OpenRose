# 0013 应用内检查更新

OpenRose 没有应用商店渠道，用户只能自己去 GitHub Releases 看有没有新版本。发版分三个渠道：正式版 `0.3.0`（tag `v0.3.0`）、测试版 `0.3.0-beta.N`（tag `v0.3.0-beta.N`，GitHub 预发布）、每日构建（固定 tag `nightly` 上滚动更新的预发布，版本 `<X.Y.Z>-dev.<main 的总提交数>+g<hash>`，见 `0012-nightly-next-patch-version.md`，写在 release 标题 `OpenRose nightly <version>` 里）。

决定：

- **放在 TSX**（`app/src/state/update.ts`、`app/src/lib/version.ts`），不放 Rust 核心。检查更新和耳机会话无关，只是一个 HTTPS GET 加界面；NSH 的 `fetch` 按 `nsh.json` 的 `capabilities.network` 授权，这里只授权 `GET api.github.com/repos/DOHEX/OpenRose/releases*`，应用的 TSX 碰不到别的地址。nshm 不用为此引入 HTTP 客户端。CLI 不检查更新。
- **数据源**是 GitHub Releases API（`/repos/DOHEX/OpenRose/releases?per_page=30`），不带凭据；草稿跳过。当前版本是 `appInfo().version`，即 `app/nsh.json` 的 `version`。NSH 自带的 `nsh-updater` 要求签名的 `latest.json` 清单、只看正式版，发版流程没有产出它，所以不用。
- **只提示，不安装**：有新版本时，设备页顶部出现提示（`查看` 打开 release 页面，`稍后` 对这个版本不再提示），设置页"更新"卡片一直显示。下载和安装由用户自己完成。
- **默认只看正式版**，设置里可以改成测试版（正式版 + 测试版）或每日构建（三者都看）。
- **启动时检查，每天最多一次**，上次成功检查的时间记在 `Storage`；用户可以关掉自动检查，关掉后不再联网，仍可手动检查。自动检查开启时，切换渠道会立刻重新检查一次；关闭自动检查或切换渠道会使尚未返回的旧请求结果作废。
- **版本比较规则**：同一渠道按 semver（`beta.N`、`dev.N` 比 N），构建元数据（`+g<hash>`）忽略。跨渠道先比核心版本号；核心相同时，正式版高于任何预发布，每日构建高于测试版（滚动的每日构建在每次发版提交之后都会从 main 重建，`dev.<count>` 是 main 的总提交数），测试版不会高于已安装的每日构建（装着的 `dev.N` 可能比新测试版旧，也可能更新，说不清，而关注每日构建的用户本来就会收到最新的那个）。正式版发布后 `nightly` 的核心版本号自动取下一个补丁版本（`0012-nightly-next-patch-version.md`），因此正式版用户切换到每日构建后可以直接收到后续每日构建的提示。
- **多个渠道都有更新时**，按上述版本顺序选出版本号最新的一个，不按 GitHub 的 `published_at` 排序（滚动更新的 `nightly` 在 `gh release edit` 后 `published_at` 保持首次创建时间不变）。
- release 的 tag、`prerelease` 标记、页面地址（必须在 `github.com/DOHEX/OpenRose/releases/` 下）三者不一致的条目一律忽略；`nightly` 的版本号从标题里取，标题没有时从正文里取，都没有就忽略。每日构建流程（`nightly.yml`）已把版本号写进 release 标题。
