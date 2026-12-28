using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Windows.Forms;
using Microsoft.Win32;

namespace CatCursorApp
{
    public partial class CatOverlayForm
    {
        private string GetSettingsPath()
        {
            return Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "catcursor.ini");
        }

        private void LoadSettings()
        {
            try
            {
                string path = GetSettingsPath();
                if (!File.Exists(path)) return;
                string[] lines = File.ReadAllLines(path);
                for (int i = 0; i < lines.Length; i++)
                {
                    string line = lines[i].Trim();
                    int eq = line.IndexOf('=');
                    if (eq <= 0) continue;
                    string k = line.Substring(0, eq).Trim().ToLowerInvariant();
                    string v = line.Substring(eq + 1).Trim();
                    if (k == "lang") _isChinese = !string.Equals(v, "en", StringComparison.OrdinalIgnoreCase);
                    else if (k == "sound") _soundEnabled = (v != "0");
                    else if (k == "keyboard") _keyboardEnabled = (v != "0");
                    else if (k == "fatigue") _fatigueEnabled = (v != "0");
                    else if (k == "dual_cat") _dualCatEnabled = (v != "0");
                    else if (k == "partner_skin")
                    {
                        int ps;
                        if (int.TryParse(v, out ps) && ps >= -1 && ps <= (int)CatSkin.DarkTabby) _partnerSkinOverride = ps;
                    }
                    else if (k == "window_perch") _perchEnabled = (v != "0");
                    else if (k == "shoo_enabled") _shooEnabled = (v != "0");
                    else if (k == "click_through") _fullClickThrough = (v == "1");
                    else if (k == "autohide_fullscreen") _autoHideFullscreen = (v != "0");
                    else if (k == "scale")
                    {
                        float sc;
                        if (float.TryParse(v, System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out sc)
                            && sc >= 0.5f && sc <= 1.5f)
                            _scale = sc;
                    }
                    else if (k == "follow")
                    {
                        if (string.Equals(v, "Snappy", StringComparison.OrdinalIgnoreCase)) _followMode = FollowMode.Snappy;
                        else if (string.Equals(v, "InstantLock", StringComparison.OrdinalIgnoreCase)) _followMode = FollowMode.InstantLock;
                        else if (string.Equals(v, "Chase", StringComparison.OrdinalIgnoreCase)) _followMode = FollowMode.Chase;
                        else _followMode = FollowMode.YarnChase;
                    }
                    else if (k == "personality")
                    {
                        if (string.Equals(v, "Aloof", StringComparison.OrdinalIgnoreCase)) _personality = CatPersonality.Aloof;
                        else if (string.Equals(v, "Clingy", StringComparison.OrdinalIgnoreCase)) _personality = CatPersonality.Clingy;
                        else if (string.Equals(v, "Lazy", StringComparison.OrdinalIgnoreCase)) _personality = CatPersonality.Lazy;
                        else if (string.Equals(v, "Chaotic", StringComparison.OrdinalIgnoreCase)) _personality = CatPersonality.Chaotic;
                        else _personality = CatPersonality.Curious;
                    }
                    else if (k == "skin")
                    {
                        if (string.Equals(v, "darktabby", StringComparison.OrdinalIgnoreCase)
                            || string.Equals(v, "black", StringComparison.OrdinalIgnoreCase)
                            || string.Equals(v, "smoke", StringComparison.OrdinalIgnoreCase))
                        {
                            _skin = CatSkin.DarkTabby; _savedCustomSkinName = null;
                        }
                        else if (v.StartsWith("custom:", StringComparison.OrdinalIgnoreCase))
                        {
                            _savedCustomSkinName = v.Substring(7).Trim();
                        }
                        else
                        {
                            _skin = CatSkin.Siamese; _savedCustomSkinName = null;
                        }
                    }
                    else if (k == "accessory")
                    {
                        if (string.Equals(v, "BellCollar", StringComparison.OrdinalIgnoreCase)) _accessory = CatAccessory.BellCollar;
                        else if (string.Equals(v, "Scarf", StringComparison.OrdinalIgnoreCase)) _accessory = CatAccessory.Scarf;
                        else if (string.Equals(v, "Sunglasses", StringComparison.OrdinalIgnoreCase)) _accessory = CatAccessory.Sunglasses;
                        else if (string.Equals(v, "PinkBow", StringComparison.OrdinalIgnoreCase)) _accessory = CatAccessory.PinkBow;
                        else _accessory = CatAccessory.None;
                    }
                    else if (k == "bones")
                    {
                        _showBones = (v == "1");
                    }
                    else if (k == "github_token")
                    {
                        _githubToken = string.IsNullOrEmpty(v) ? null : v;
                    }
                }
            }
            catch { }
        }

        private void SaveSettings()
        {
            try
            {
                string skinVal = (_customSkin != null) ? ("custom:" + _customSkin.Name) : _skin.ToString().ToLowerInvariant();
                string content =
                    "skin=" + skinVal + "\r\n" +
                    "scale=" + _scale.ToString("0.00", System.Globalization.CultureInfo.InvariantCulture) + "\r\n" +
                    "follow=" + _followMode.ToString() + "\r\n" +
                    "personality=" + _personality.ToString() + "\r\n" +
                    "accessory=" + _accessory.ToString() + "\r\n" +
                    "sound=" + (_soundEnabled ? "1" : "0") + "\r\n" +
                    "keyboard=" + (_keyboardEnabled ? "1" : "0") + "\r\n" +
                    "fatigue=" + (_fatigueEnabled ? "1" : "0") + "\r\n" +
                    "dual_cat=" + (_dualCatEnabled ? "1" : "0") + "\r\n" +
                    "partner_skin=" + _partnerSkinOverride.ToString() + "\r\n" +
                    "window_perch=" + (_perchEnabled ? "1" : "0") + "\r\n" +
                    "shoo_enabled=" + (_shooEnabled ? "1" : "0") + "\r\n" +
                    "click_through=" + (_fullClickThrough ? "1" : "0") + "\r\n" +
                    "autohide_fullscreen=" + (_autoHideFullscreen ? "1" : "0") + "\r\n" +
                    "bones=" + (_showBones ? "1" : "0") + "\r\n" +
                    "lang=" + (_isChinese ? "zh" : "en") + "\r\n";
                if (!string.IsNullOrEmpty(_githubToken))
                {
                    content += "github_token=" + _githubToken + "\r\n";
                }
                File.WriteAllText(GetSettingsPath(), content, new System.Text.UTF8Encoding(false));
            }
            catch { }
        }

        private void TrimWorkingSet()
        {
            try
            {
                GC.Collect(2, GCCollectionMode.Optimized);
                GC.WaitForPendingFinalizers();
                using (Process p = Process.GetCurrentProcess())
                {
                    Native.SetProcessWorkingSetSize(p.Handle, (IntPtr)(-1), (IntPtr)(-1));
                }
            }
            catch { }
        }

        private void SetLanguage(bool chinese)
        {
            if (_isChinese == chinese) return;
            _isChinese = chinese;
            ContextMenuStrip oldMenu = _tray.ContextMenuStrip;
            _tray.ContextMenuStrip = BuildTrayMenu();
            _tray.Text = T("桌面小猫光标（左键设置面板｜右键快捷菜单）", "Cat Cursor (Left-click: Settings | Right-click: Menu)");
            if (oldMenu != null) oldMenu.Dispose();
            SaveSettings();
            NotifySettingsForm();
        }

        private void NotifySettingsForm()
        {
            if (_settingsForm != null && !_settingsForm.IsDisposed)
            {
                _settingsForm.RefreshAll(true);
            }
        }

        public void OpenSettingsWindow()
        {
            if (_settingsForm == null || _settingsForm.IsDisposed)
            {
                _settingsForm = new SettingsForm(this);
                _settingsForm.FormClosed += delegate
                {
                    _settingsForm = null;
                    TrimWorkingSet();
                };
                _settingsForm.Show();
            }
            else
            {
                if (_settingsForm.WindowState == FormWindowState.Minimized)
                    _settingsForm.WindowState = FormWindowState.Normal;
                _settingsForm.RefreshAll(true);
            }
            _settingsForm.Activate();
            _settingsForm.BringToFront();
        }

        // Streamlined quick tray menu (full controls live cleanly in SettingsForm)
        private ContextMenuStrip BuildTrayMenu()
        {
            ContextMenuStrip menu = new ContextMenuStrip();
            menu.Opening += delegate
            {
                if (_miSelfPlayAction != null)
                {
                    _miSelfPlayAction.Text = _selfPlayMode
                        ? T("解除专注待机 · 叫小猫回来", "Wake from Solo Standby")
                        : T("去任务栏专注待机", "Go to Taskbar Solo Standby");
                }
                if (_miShooAction != null)
                {
                    _miShooAction.Text = (_shooPhase != 0)
                        ? T("把小猫叫回来 (角落睡觉中)", "Call Cat Back (Napping in Corner)")
                        : T("让小猫去右下角睡觉", "Send Cat to Bottom-Right Corner");
                }
                if (_miClickThrough != null) _miClickThrough.Checked = _fullClickThrough;
                if (_miMuteSound != null) _miMuteSound.Checked = !_soundEnabled;
                if (_miPause != null) _miPause.Checked = _paused;
            };

            ToolStripMenuItem miSettings = new ToolStripMenuItem(T("打开设置面板", "Open Preferences"), null, delegate { OpenSettingsWindow(); });
            miSettings.Font = ModernTrayMenu.BoldFont;
            menu.Items.Add(miSettings);
            menu.Items.Add(new ToolStripSeparator());

            _miSiamese = new ToolStripMenuItem(T("暹罗猫", "Siamese"), null, delegate { SetSkin(CatSkin.Siamese); });
            _miDarkTabby = new ToolStripMenuItem(T("黑烟虎斑狸花", "Dark Tabby"), null, delegate { SetSkin(CatSkin.DarkTabby); });
            UpdateBuiltInSkinChecks();
            menu.Items.Add(_miSiamese);
            menu.Items.Add(_miDarkTabby);

            ToolStripMenuItem accMenu = new ToolStripMenuItem(T("配饰换装", "Dress Up"));
            _miAccNone = new ToolStripMenuItem(T("无配饰 (原生态裸猫)", "None (Natural)"), null, delegate { SetAccessory(CatAccessory.None); });
            _miAccBell = new ToolStripMenuItem(T("红项圈 + 小金铃铛", "Red Collar && Gold Bell"), null, delegate { SetAccessory(CatAccessory.BellCollar); });
            _miAccScarf = new ToolStripMenuItem(T("薄荷绿针织围巾", "Mint Knit Scarf"), null, delegate { SetAccessory(CatAccessory.Scarf); });
            _miAccShades = new ToolStripMenuItem(T("酷炫飞行员墨镜", "Aviator Sunglasses"), null, delegate { SetAccessory(CatAccessory.Sunglasses); });
            _miAccBow = new ToolStripMenuItem(T("樱花粉蝴蝶结", "Sakura Pink Bow"), null, delegate { SetAccessory(CatAccessory.PinkBow); });
            UpdateAccessoryChecks();
            accMenu.DropDownItems.Add(_miAccNone);
            accMenu.DropDownItems.Add(_miAccBell);
            accMenu.DropDownItems.Add(_miAccScarf);
            accMenu.DropDownItems.Add(_miAccShades);
            accMenu.DropDownItems.Add(_miAccBow);
            menu.Items.Add(accMenu);

            ToolStripMenuItem persMenu = new ToolStripMenuItem(T("猫咪性格", "Cat Personality"));
            _miPersAloof = new ToolStripMenuItem(T("高冷主子", "Aloof Boss"), null, delegate { SetPersonality(CatPersonality.Aloof); });
            _miPersCurious = new ToolStripMenuItem(T("好奇宝宝 (默认)", "Curious Kitty"), null, delegate { SetPersonality(CatPersonality.Curious); });
            _miPersClingy = new ToolStripMenuItem(T("热情粘人", "Clingy Puppy-Cat"), null, delegate { SetPersonality(CatPersonality.Clingy); });
            _miPersLazy = new ToolStripMenuItem(T("佛系懒猫", "Lazy Loaf"), null, delegate { SetPersonality(CatPersonality.Lazy); });
            _miPersChaotic = new ToolStripMenuItem(T("跑酷戏精", "Chaotic Zoomies"), null, delegate { SetPersonality(CatPersonality.Chaotic); });
            UpdatePersonalityChecks();
            persMenu.DropDownItems.Add(_miPersAloof);
            persMenu.DropDownItems.Add(_miPersCurious);
            persMenu.DropDownItems.Add(_miPersClingy);
            persMenu.DropDownItems.Add(_miPersLazy);
            persMenu.DropDownItems.Add(_miPersChaotic);
            menu.Items.Add(persMenu);

            _miCustomSkinsRoot = new ToolStripMenuItem(T("自定义皮肤", "Custom Skins"));
            RebuildCustomSkinsMenu();
            menu.Items.Add(_miCustomSkinsRoot);

            menu.Items.Add(new ToolStripSeparator());

            _miSelfPlayAction = new ToolStripMenuItem(
                _selfPlayMode ? T("解除专注待机 · 叫小猫回来", "Wake from Solo Standby") : T("去任务栏专注待机", "Go to Taskbar Solo Standby"),
                null,
                delegate
                {
                    if (_selfPlayMode) ExitSelfPlayMode(true);
                    else SendToTaskbarSelfPlay();
                    NotifySettingsForm();
                });
            menu.Items.Add(_miSelfPlayAction);

            _miShooAction = new ToolStripMenuItem(
                (_shooPhase != 0) ? T("把小猫叫回来 (角落睡觉中)", "Call Cat Back (Napping in Corner)") : T("让小猫去右下角睡觉", "Send Cat to Bottom-Right Corner"),
                null,
                delegate
                {
                    if (_shooPhase != 0) RecallFromCorner(true);
                    else ShooToCorner();
                    NotifySettingsForm();
                });
            menu.Items.Add(_miShooAction);

            _miClickThrough = new ToolStripMenuItem(T("完全鼠标穿透（绝不挡鼠标）", "Full Click-Through (Never Block Mouse)"), null, delegate
            {
                SetFullClickThroughFromUi(!_fullClickThrough);
                NotifySettingsForm();
            });
            _miClickThrough.Checked = _fullClickThrough;
            menu.Items.Add(_miClickThrough);

            _miMuteSound = new ToolStripMenuItem(T("静音模式", "Mute Sound"), null, delegate
            {
                SetSoundEnabledFromUi(!_soundEnabled);
                NotifySettingsForm();
            });
            _miMuteSound.Checked = !_soundEnabled;
            menu.Items.Add(_miMuteSound);

            _miPause = new ToolStripMenuItem(T("暂停 / 隐藏小猫", "Pause / Hide Cat"), null, delegate
            {
                SetPausedFromUi(!_paused);
                NotifySettingsForm();
            });
            _miPause.Checked = _paused;
            menu.Items.Add(_miPause);

            _miUpdate = new ToolStripMenuItem(GetUpdateMenuLabel(), null, delegate { CheckForUpdates(false); });
            menu.Items.Add(_miUpdate);

            menu.Items.Add(new ToolStripSeparator());
            menu.Items.Add(T("退出 CatCursor", "Quit CatCursor"), null, delegate { Close(); });
            ModernTrayMenu.Apply(menu);
            return menu;
        }

        private string GetUpdateMenuLabel()
        {
            if (_availableRelease != null && !string.IsNullOrEmpty(_availableRelease.TagName))
            {
                return T("发现新版本 " + _availableRelease.TagName + " — 点击更新", "Update Available (" + _availableRelease.TagName + ")...");
            }
            return T("检查更新 (v" + AppVersion.Current + ")...", "Check for Updates (v" + AppVersion.Current + ")...");
        }

        private void StartDelayedUpdateCheck()
        {
            System.Threading.Thread t = new System.Threading.Thread(delegate()
            {
                try
                {
                    System.Threading.Thread.Sleep(6000);
                    if (!IsDisposed) CheckForUpdates(true);
                }
                catch { }
            });
            t.IsBackground = true;
            t.Start();
        }

        private void CheckForUpdates(bool silent)
        {
            if (_updateCheckRunning)
            {
                if (!silent)
                {
                    MessageBox.Show(
                        T("正在检查更新，请稍候...", "Already checking for updates, please wait..."),
                        "CatCursor",
                        MessageBoxButtons.OK,
                        MessageBoxIcon.Information);
                }
                return;
            }

            _updateCheckRunning = true;
            System.Threading.Thread worker = new System.Threading.Thread(delegate()
            {
                UpdateCheckResult result = Updater.CheckLatest(_githubToken);
                _updateCheckRunning = false;
                if (IsDisposed || !IsHandleCreated) return;

                try
                {
                    BeginInvoke((Action)delegate()
                    {
                        HandleUpdateCheckResult(result, silent);
                    });
                }
                catch { }
            });
            worker.IsBackground = true;
            worker.Start();
        }

        private void HandleUpdateCheckResult(UpdateCheckResult result, bool silent)
        {
            if (IsDisposed) return;

            if (!result.Success)
            {
                if (silent) return;
                string msg;
                if (result.IsNotFound)
                {
                    msg = T(
                        "未找到已发布的版本（404）。\r\n\r\n如果仓库尚未发布 Release，或当前为私有仓库，请先发布版本或将仓库设为公开（或在 catcursor.ini 中配置 github_token）。",
                        "No published GitHub release found (404).\r\n\r\nMake sure a Release is published and the repo is public (or set github_token in catcursor.ini).");
                }
                else
                {
                    msg = T("检查更新失败：\r\n", "Failed to check for updates:\r\n") + result.ErrorMessage;
                }
                MessageBox.Show(msg, "CatCursor", MessageBoxButtons.OK, MessageBoxIcon.Warning);
                return;
            }

            if (!result.HasUpdate)
            {
                _availableRelease = null;
                if (_miUpdate != null) _miUpdate.Text = GetUpdateMenuLabel();
                if (!silent)
                {
                    MessageBox.Show(
                        T("当前已是最新版本（v" + AppVersion.Current + "）。", "You are already on the latest version (v" + AppVersion.Current + ")."),
                        "CatCursor",
                        MessageBoxButtons.OK,
                        MessageBoxIcon.Information);
                }
                return;
            }

            _availableRelease = result.Latest;
            if (_miUpdate != null) _miUpdate.Text = GetUpdateMenuLabel();

            if (silent)
            {
                try
                {
                    _tray.ShowBalloonTip(
                        4500,
                        T("CatCursor 发现新版本 " + result.Latest.TagName, "CatCursor Update Available: " + result.Latest.TagName),
                        T("右键托盘图标点击「发现新版本」即可一键升级。", "Right-click the tray icon and click Update Available to upgrade."),
                        ToolTipIcon.Info);
                }
                catch { }
                return;
            }

            string notes = (result.Latest.Notes ?? "").Trim();
            if (notes.Length > 360) notes = notes.Substring(0, 360) + "...";
            string prompt = T(
                "发现新版本：" + result.Latest.TagName + "（当前 v" + AppVersion.Current + "）\r\n" +
                (notes.Length > 0 ? ("\r\n更新内容：\r\n" + notes + "\r\n") : "") +
                "\r\n是否立即下载并自动更新重启？（你的皮肤和配置会完整保留）",
                "New version available: " + result.Latest.TagName + " (current v" + AppVersion.Current + ")\r\n" +
                (notes.Length > 0 ? ("\r\nRelease notes:\r\n" + notes + "\r\n") : "") +
                "\r\nDownload, replace, and restart now? (Your skins and settings are preserved.)");

            DialogResult ans = MessageBox.Show(prompt, "CatCursor", MessageBoxButtons.YesNo, MessageBoxIcon.Question);
            if (ans != DialogResult.Yes) return;

            StartDownloadAndInstall(result.Latest);
        }

        private void StartDownloadAndInstall(ReleaseInfo release)
        {
            if (_updateCheckRunning) return;
            _updateCheckRunning = true;
            if (_miUpdate != null) _miUpdate.Text = T("正在下载更新...", "Downloading update...");

            System.Threading.Thread dl = new System.Threading.Thread(delegate()
            {
                string err;
                string staged = Updater.DownloadAndStageExe(release, _githubToken, out err);
                _updateCheckRunning = false;
                if (IsDisposed || !IsHandleCreated) return;

                try
                {
                    BeginInvoke((Action)delegate()
                    {
                        if (string.IsNullOrEmpty(staged))
                        {
                            if (_miUpdate != null) _miUpdate.Text = GetUpdateMenuLabel();
                            MessageBox.Show(
                                T("下载更新失败：\r\n", "Failed to download update:\r\n") + err,
                                "CatCursor",
                                MessageBoxButtons.OK,
                                MessageBoxIcon.Error);
                            return;
                        }

                        try
                        {
                            Updater.LaunchSwapAndRestart(staged);
                            Close();
                        }
                        catch (Exception ex)
                        {
                            if (_miUpdate != null) _miUpdate.Text = GetUpdateMenuLabel();
                            MessageBox.Show(
                                T("启动更新程序失败：\r\n", "Failed to launch updater:\r\n") + ex.Message,
                                "CatCursor",
                                MessageBoxButtons.OK,
                                MessageBoxIcon.Error);
                        }
                    });
                }
                catch { }
            });
            dl.IsBackground = true;
            dl.Start();
        }

        private string GetSkinsDir()
        {
            return Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "skins");
        }

        private string GetActiveMeowWav()
        {
            return (_customSkin != null) ? _customSkin.CustomMeowWavPath : null;
        }

        private void EnsureSkinsFolderWithReadme()
        {
            string dir = GetSkinsDir();
            if (!Directory.Exists(dir)) Directory.CreateDirectory(dir);
            string readme = Path.Combine(dir, "README.md");
            if (!File.Exists(readme))
            {
                File.WriteAllText(readme, SkinsReadmeMarkdown, new System.Text.UTF8Encoding(false));
            }
        }

        private const string SkinsReadmeMarkdown = @"# CatCursor 自定义皮肤指南 & AI 生图 Prompt

支持透明背景 `.gif`（推荐，支持循环动画）、`.png` 以及直接导入 **`.zip` 皮肤压缩包**。

- **最简导入**：右键系统托盘小猫 → **`自定义皮肤 (GIF / PNG)` → `导入皮肤 (.zip / GIF / PNG)...`**，选中文件即自动导入并切换。
- **手动放入**：直接把 `.zip` / `.gif` / `.png` 或子文件夹放进本目录（`skins\`），点 **`刷新皮肤列表`** 即可秒切，无需重启程序（切换后自动保存在 `catcursor.ini`，下次打开自动恢复）。

---

## 📁 三种皮肤形态

### 方式 1：单图极简模式（最快）
直接把单个透明底 `角色名.gif` 或 `角色名.png` 丢进 `skins\` 根目录（例如 `skins\三花猫.gif`），程序会自动套用全部交互动效（左右镜像、走路小弹跳、点击弹起、打字火花、滚轮翻滚、猛晃晕倒、`MEOW!` 气泡、睡眠 `Z z`）。

### 方式 2：直接放 `.zip` 皮肤包（免解压）
把包含下表动作文件的压缩包（例如 `mica-pet-skin.zip`）直接丢进 `skins\`，无需手动解压。

### 方式 3：多动作文件夹模式
在 `skins\` 下新建子文件夹（例如 `skins\我的角色\`），按下方文件名放入各动作的 `.gif` / `.png`（按需放几个即可，未提供的动作会自动回退到 `idle`；若同名 `.gif` 与 `.png` 共存，优先加载动态 `.gif`，单帧静态图优先高色深 `.png`；`typing.gif` 会按真实敲击节奏逐帧同步拍打）。

---

## 📋 文件命名与触发场景对照表

| 推荐文件名 | 程序也认的别名 | 什么时候触发 | 建议动作 | 优先级 |
| :--- | :--- | :--- | :--- | :--- |
| `idle.gif` | *(必选兜底)* | 鼠标静止、默认待机 | 乖巧坐姿、轻微呼吸/眨眼/摇尾 | **核心必做** |
| `walk.gif` | `move` | 正常移动鼠标 | 轻快小步走 | **核心必做** |
| `typing.gif` | `type` / `bongo` | 敲键盘打字时 | 低头双爪交替拍打（Bongo Cat 感） | **核心必做** |
| `sleep.gif` | `rest` | 按性格随机闲置作息后蜷睡 | 蜷成一团闭眼打盹 | **核心必做** |
| `click.gif` | *(左/右/中通用)* | 任意点击（无细分时） | 抬爪拍一下/小跳跃 | **核心必做** |
| `run.gif` | *(缺省退回 `walk`)* | 快速移动鼠标 | 伸展身子飞奔 | 进阶 |
| `left.gif` | `left_click` | 鼠标左键点击 | 举起一只前爪（左/前）拍击 | 进阶 |
| `right.gif` | `right_click` | 鼠标右键点击 | 举起另一只前爪挥爪/拍击 | 进阶 |
| `middle.gif` | `middle_click` | 鼠标中键点击 | 高举双爪惊喜/投降状 | 进阶 |
| `drag.gif` | `stretch` | 按住左键拖拽文件/窗口 | 压低前身伸长扒拉/拖拽感 | 进阶 |
| `stretch.gif` | *(缺省退回 `drag`)* | 准备去休息前伸懒腰过渡 | 伸大懒腰（翘屁股压前爪） | 进阶 |
| `scroll.gif` | `roll` | 滚动鼠标滚轮 | 缩成圆球向前翻滚 | 进阶 |
| `meow.gif` | `volume` | 调节系统音量 | 抬头张嘴叫唤 | 进阶 |
| `purr.gif` | `shake_gently` | 轻晃鼠标（撸它） | 眯眼开心摇摆/蹭蹭 | 进阶 |
| `dizzy.gif` | `shake_hard` / `fall` | 猛烈甩动鼠标 | 四脚朝天翻倒晕菜（蚊香眼/X眼） | 进阶 |
| `load.gif` | `loading` | 系统鼠标变转圈等待时 | 歪头盯视/思考状 | 进阶 |
| `tired.gif` | `pant` | 连续狂奔跑累了 | 原地趴平喘气歇息 | 进阶 |
| `pounce_crouch.gif` | `crouch` | 逗猫准备扑跳蓄力 | 压低前胸翘屁股扭动蓄力 | 进阶 |
| `pounce_leap.gif` | `pounce` / `jump` | 腾空扑跳抓光标 | 空中伸展前扑状 | 进阶 |
| `meow.wav` | *(可选音频)* | 调音量时播放（目前仅文件夹格式皮肤支持；ZIP 皮肤包仅加载图片帧） | 0.3~0.5 秒专属短音效 | 可选 |

---

## ✨ 直接复制给 AI Agent / Muse / 生图软件的 Prompt

> 把下面的【角色设定】替换成你想要的角色（也可以直接附上你家宠物或角色照片），整段发给 AI Agent / Muse / 即梦 / GPT / Gemini 即可。

```markdown
" + AiSkinPromptText + @"
```
";

        private const string AiSkinPromptText = @"我要为一个桌面鼠标伴侣程序（CatCursor）制作一套自定义皮肤素材（透明底 GIF 或 PNG），请严格按照以下技术规格和动作清单生成。

## 1. 角色设定（按需替换）
- 角色：【把这里换成你想要的角色，例如：一只圆滚滚的橘白胖猫 / 戴墨镜的柴犬 / 像素风小幽灵】
- 风格：极简 Q 版扁平贴纸风（die-cut sticker），线条干净、对比度高、缩小到 60px 时轮廓依然一眼清晰。

## 2. 必须严格遵守的技术与画风规范（非常重要）
1. **画布与格式**：正方形画布（推荐 256×256 或 512×512），**100% 透明背景**（Alpha 透明底的 GIF 或 PNG，严禁出现纯白底、灰白棋盘格、纯色背景块）。
2. **主体占比与居中**：角色居中，主体占画布宽高约 75%~82%，四周保留约 10% 安全边距（不要贴边被裁切），且**所有动作的脚底基线、角色大小比例必须严格一致**，避免切换动作时忽大忽小或跳位。
3. **统一朝向**：角色默认**面朝右侧（向右看 / 向右走）**。程序向左移动时会自动水平镜像，所以**不要在角色身上画任何不对称的文字或数字**。
4. **白色贴纸描边**：角色最外圈统一带一圈干净、粗细一致的 **纯白色贴纸外描边**（按 256px 画布约 8~10px 宽），确保在深色代码编辑器和浅色网页上都清晰醒目。
5. **严禁画入以下元素**（程序会自动动态叠加，画进去会重影或镜像反掉）：
   - 不要画地面投影 / 阴影
   - 不要画对话气泡或任何文字（如 ""MEOW!""）
   - 不要画睡觉的 ""Z z z"" 字母、晕倒的旋转星星、爱心、敲击火花等外部漂浮特效
6. **GIF 动画规范**（若生成 GIF）：无缝循环（loop forever），每动作 4~8 帧、帧间隔 80~120ms，轮廓清晰无半透明杂边噪点。

## 3. 动作与命名清单
请严格按以下英文文件名输出（先给我「方案 A：5 个核心动作」，若效果满意我再让你补齐「方案 B：全部 15 个进阶动作」）：

### 方案 A（极速核心 5 件套，覆盖 80% 日常场景）
1. `idle` — 待机：端坐或站立面朝右，轻微呼吸/眨眼/尾巴轻摆。
2. `walk` — 行走：侧身向右轻快迈步走路循环。
3. `typing` — 打字（Bongo Cat 风格）：面朝前微低头，左右前爪交替快速向下拍打桌面。
4. `click` — 点击：俏皮抬起一只前爪向前拍击/轻跳。
5. `sleep` — 休息睡觉：蜷成圆团趴下闭眼安静打盹（不要画 Zzz）。

### 方案 B（完整 15 件套补齐动作）
6. `run` — 奔跑：压低身体大步向右飞奔。
7. `left` — 左键点击：单独高举左前爪拍一下。
8. `right` — 右键点击：单独高举右前爪挥爪/拍一下。
9. `middle` — 中键点击：高举双爪呈开心/投降状。
10. `drag` — 拖拽：前身趴低、双前爪向前扒拉用力拉扯状。
11. `stretch` — 伸懒腰：前爪伸直压低、臀部翘起伸大懒腰。
12. `scroll` — 滚轮滚动：整只缩成圆滚滚的一团做向前翻滚循环。
13. `meow` — 调音量叫唤：微微抬头张开小嘴发声（不要画文字气泡）。
14. `purr` — 轻晃鼠标被撸：幸福眯成弯弯眼、身体轻微陶醉晃动（不要画爱心）。
15. `dizzy` — 猛晃鼠标晕倒：四脚朝天仰面翻倒、眼睛变晕眩状（不要画星星）。
16. `load` — 系统加载等待：坐正歪头专注思考/盯视。
17. `tired` — 跑累喘气：原地趴平吐舌歇息（不要画汗滴）。
18. `pounce_crouch` / `pounce_leap` — 逗猫伏低扭屁股蓄力 / 腾空前扑。

请先确认角色三视图与 `idle` 样图，我确认画风后再批量生成其余动作并按上述文件名打包成 `.zip` 给我。";

        private void RebuildCustomSkinsMenu()
        {
            if (_miCustomSkinsRoot == null) return;
            _miCustomSkinsRoot.DropDownItems.Clear();
            _discoveredSkins = CustomSkinPack.Discover(GetSkinsDir());

            if (_discoveredSkins.Count == 0)
            {
                ToolStripMenuItem empty = new ToolStripMenuItem(T("(暂无自定义皮肤 — 将 .zip / GIF / PNG 放入 skins\\)", "(No custom skins yet — drop .zip / GIF / PNG in skins\\)"));
                empty.Enabled = false;
                _miCustomSkinsRoot.DropDownItems.Add(empty);
            }
            else
            {
                for (int i = 0; i < _discoveredSkins.Count; i++)
                {
                    CustomSkinEntry entry = _discoveredSkins[i];
                    string tag = entry.IsFolder ? T(" [皮肤包]", " [Pack]") : (entry.IsZip ? " [ZIP]" : "");
                    ToolStripMenuItem item = new ToolStripMenuItem(entry.Name + tag, null, delegate { SelectCustomSkin(entry, false); });
                    item.Checked = (_customSkin != null && string.Equals(_customSkin.Name, entry.Name, StringComparison.OrdinalIgnoreCase));
                    _miCustomSkinsRoot.DropDownItems.Add(item);
                }
            }

            _miCustomSkinsRoot.DropDownItems.Add(new ToolStripSeparator());
            _miCustomSkinsRoot.DropDownItems.Add(T("导入皮肤 (.zip / GIF / PNG)...", "Import Skin (.zip / GIF / PNG)..."), null, delegate
            {
                ImportSkinDialog();
            });
            _miCustomSkinsRoot.DropDownItems.Add(T("一键复制 AI Agent 生图 Prompt", "Copy AI Agent Skin Prompt"), null, delegate
            {
                CopyAiSkinPrompt();
            });
            _miCustomSkinsRoot.DropDownItems.Add(T("如何用 AI Agent 制作专属皮肤...", "How to Create Skins with AI Agent..."), null, delegate
            {
                ShowAiSkinGuide();
            });
            _miCustomSkinsRoot.DropDownItems.Add(T("打开皮肤目录...", "Open Skins Folder..."), null, delegate
            {
                try
                {
                    EnsureSkinsFolderWithReadme();
                    Process.Start(new ProcessStartInfo(GetSkinsDir()) { UseShellExecute = true });
                }
                catch { }
            });
            _miCustomSkinsRoot.DropDownItems.Add(T("刷新皮肤列表", "Reload Skins"), null, delegate
            {
                RebuildCustomSkinsMenu();
            });
            ModernTrayMenu.StyleDropDown(_miCustomSkinsRoot.DropDown);
        }

        private void CopyAiSkinPrompt()
        {
            try
            {
                EnsureSkinsFolderWithReadme();
                Clipboard.SetText(AiSkinPromptText);
                MessageBox.Show(
                    T("已复制 AI Agent 生图 Prompt 到剪贴板！\r\n\r\n直接粘贴发给你的 AI Agent / Muse / 生图工具（可顺手附上你家宠物或角色照片），把生成的 .zip / .gif / .png 通过「导入皮肤...」导入即可秒换。",
                      "AI Agent skin prompt copied to clipboard!\r\n\r\nPaste it into your AI Agent / Muse / image tool (attach a photo of your pet or character if you like), then import the generated .zip / .gif / .png via 'Import Skin...'."),
                    "CatCursor",
                    MessageBoxButtons.OK,
                    MessageBoxIcon.Information);
            }
            catch { }
        }

        private void ShowAiSkinGuide()
        {
            EnsureSkinsFolderWithReadme();
            string msg = T(
                "本程序内置了作者家的两只小猫（暹罗 + 黑烟虎斑狸花），\r\n" +
                "如果你想换成自己家的宠物、二次元角色或任意形象，3 步就能搞定：\r\n\r\n" +
                "【第 1 步】点菜单里的「一键复制 AI Agent 生图 Prompt」\r\n" +
                "   发给你的 AI Agent / Muse / 生图工具（可附上宠物或角色参考图），\r\n" +
                "   让它按规范生成透明底 GIF / PNG 并打包成 .zip。\r\n" +
                "   （懒人版：哪怕只生成 1 张透明底 idle.gif / .png 也能直接用！）\r\n\r\n" +
                "【第 2 步】点「导入皮肤 (.zip / GIF / PNG)...」\r\n" +
                "   直接选中 .zip 压缩包或单张图，无需手动解压，立刻自动切换生效。\r\n\r\n" +
                "【第 3 步】完整动作命名规范与可选音效 (meow.wav)\r\n" +
                "   已自动写入皮肤目录的 skins\\README.md，随时可打开查看。\r\n\r\n" +
                "要现在直接复制 AI 生图 Prompt 到剪贴板吗？",
                "CatCursor ships with 2 built-in cats (Siamese & Dark Tabby).\r\n" +
                "Want your own pet or character? Make any skin with an AI Agent in 3 steps:\r\n\r\n" +
                "1. Click 'Copy AI Agent Skin Prompt' and send it to your AI Agent / Muse\r\n" +
                "   (attach your pet or character reference photo if you like).\r\n" +
                "   Even a single transparent .gif or .png works right away!\r\n\r\n" +
                "2. Click 'Import Skin (.zip / GIF / PNG)...' and pick the generated file.\r\n" +
                "   No manual unzipping needed — it switches immediately.\r\n\r\n" +
                "3. Full action filename list & optional meow.wav guide are saved in skins\\README.md.\r\n\r\n" +
                "Copy the AI Agent prompt to your clipboard now?");
            DialogResult res = MessageBox.Show(msg, T("用 AI Agent 制作专属皮肤", "Create Skins with AI Agent"), MessageBoxButtons.YesNo, MessageBoxIcon.Information);
            if (res == DialogResult.Yes)
            {
                try { Clipboard.SetText(AiSkinPromptText); } catch { }
            }
        }

        private void ImportSkinDialog()
        {
            try
            {
                using (OpenFileDialog ofd = new OpenFileDialog())
                {
                    ofd.Title = T("选择皮肤压缩包或图片", "Choose Skin Pack (.zip) or Image (GIF / PNG)");
                    ofd.Filter = T("皮肤文件 (*.zip;*.gif;*.png)|*.zip;*.gif;*.png|所有文件 (*.*)|*.*", "Skin Files (*.zip;*.gif;*.png)|*.zip;*.gif;*.png|All Files (*.*)|*.*");
                    if (ofd.ShowDialog() != DialogResult.OK) return;

                    string src = ofd.FileName;
                    string ext = Path.GetExtension(src).ToLowerInvariant();
                    CustomSkinEntry probe = new CustomSkinEntry
                    {
                        Name = Path.GetFileNameWithoutExtension(src),
                        Path = src,
                        IsFolder = false,
                        IsZip = (ext == ".zip")
                    };

                    int spriteCount = 0;
                    CustomSkinPack testPack = null;
                    try
                    {
                        testPack = CustomSkinPack.Load(probe);
                        if (testPack == null || testPack.Fallback == null)
                        {
                            MessageBox.Show(
                                T("皮肤加载失败：未在该文件中找到有效的图片帧（支持 .zip / .gif / .png）。\r\n现有皮肤未被修改。",
                                  "Failed to load skin: no valid image frames found (.zip / .gif / .png).\r\nExisting skins were not modified."),
                                "CatCursor",
                                MessageBoxButtons.OK,
                                MessageBoxIcon.Warning);
                            return;
                        }
                        spriteCount = testPack.Sprites.Count;
                    }
                    catch (Exception ex)
                    {
                        MessageBox.Show(
                            T("皮肤加载失败，未能识别该文件：\r\n", "Failed to load skin file:\r\n")
                            + ex.Message
                            + T("\r\n\r\n现有皮肤未被修改。", "\r\n\r\nExisting skins were not modified."),
                            "CatCursor",
                            MessageBoxButtons.OK,
                            MessageBoxIcon.Warning);
                        return;
                    }
                    finally
                    {
                        if (testPack != null) testPack.Dispose();
                    }

                    EnsureSkinsFolderWithReadme();
                    string skinsDir = GetSkinsDir();
                    string fullSrc = Path.GetFullPath(src);
                    string baseName = Path.GetFileNameWithoutExtension(src);
                    string origExt = Path.GetExtension(src);
                    string dest = Path.Combine(skinsDir, baseName + origExt);
                    if (!string.Equals(fullSrc, Path.GetFullPath(dest), StringComparison.OrdinalIgnoreCase))
                    {
                        System.Collections.Generic.List<CustomSkinEntry> existingSkins = CustomSkinPack.Discover(skinsDir);
                        int suffix = 2;
                        while (true)
                        {
                            string candidateName = Path.GetFileNameWithoutExtension(dest);
                            bool nameTaken = File.Exists(dest) || Directory.Exists(Path.Combine(skinsDir, candidateName));
                            if (!nameTaken)
                            {
                                for (int k = 0; k < existingSkins.Count; k++)
                                {
                                    if (string.Equals(existingSkins[k].Name, candidateName, StringComparison.OrdinalIgnoreCase))
                                    {
                                        nameTaken = true;
                                        break;
                                    }
                                }
                            }
                            if (!nameTaken) break;
                            dest = Path.Combine(skinsDir, baseName + " (" + suffix + ")" + origExt);
                            suffix++;
                        }
                        File.Copy(src, dest, false);
                    }

                    RebuildCustomSkinsMenu();
                    string fullDest = Path.GetFullPath(dest);
                    for (int i = 0; i < _discoveredSkins.Count; i++)
                    {
                        if (string.Equals(Path.GetFullPath(_discoveredSkins[i].Path), fullDest, StringComparison.OrdinalIgnoreCase))
                        {
                            SelectCustomSkin(_discoveredSkins[i], false);
                            try
                            {
                                _tray.ShowBalloonTip(
                                    3500,
                                    T("自定义皮肤导入成功", "Custom Skin Imported"),
                                    T("已导入 2D 皮肤「" + _discoveredSkins[i].Name + "」，识别到 " + spriteCount + " 个动作，其余使用默认图。",
                                      "Imported 2D skin \"" + _discoveredSkins[i].Name + "\" (" + spriteCount + " actions recognized; others use default)."),
                                    ToolTipIcon.Info);
                            }
                            catch { }
                            break;
                        }
                    }
                }
            }
            catch (Exception ex)
            {
                MessageBox.Show(
                    T("导入皮肤时发生错误：\r\n", "Error importing skin:\r\n") + ex.Message,
                    "CatCursor",
                    MessageBoxButtons.OK,
                    MessageBoxIcon.Error);
            }
        }

        private void SelectCustomSkin(CustomSkinEntry entry, bool silent)
        {
            try
            {
                CustomSkinPack loaded = CustomSkinPack.Load(entry);
                if (loaded.Fallback == null)
                {
                    loaded.Dispose();
                    return;
                }
                CustomSkinPack oldCustom = _customSkin;
                _customSkin = loaded;
                _savedCustomSkinName = loaded.Name;
                UpdateBuiltInSkinChecks();
                RebuildCustomSkinsMenu();

                Icon old = _tray.Icon;
                _tray.Icon = CatRenderer.CreateIconFromBitmap(_customSkin.Fallback.Frames[0]);
                if (old != null) old.Dispose();

                _forceRender = true;
                InvalidatePaperCatSnapshot();
                ResetLiquidAndCrushState();
                NotifySettingsForm();
                if (oldCustom != null) oldCustom.Dispose();
                if (!silent)
                {
                    SaveSettings();
                    TriggerState(CatState.Meow, 0.9f);
                    _meowBubbleTimer = 0.9f;
                    if (_soundEnabled) CatSound.PlayMeow(_lastVolumeScalar, GetActiveMeowWav());
                }
                TrimWorkingSet();
            }
            catch { }
        }

        private void SetAccessory(CatAccessory acc)
        {
            _accessory = acc;
            UpdateAccessoryChecks();
            _forceRender = true;
            if (_partnerCat != null && _partnerCat.Visible) _partnerCat.MarkDirty();
            SaveSettings();
            NotifySettingsForm();
        }

        private void UpdateAccessoryChecks()
        {
            if (_miAccNone != null) _miAccNone.Checked = (_accessory == CatAccessory.None);
            if (_miAccBell != null) _miAccBell.Checked = (_accessory == CatAccessory.BellCollar);
            if (_miAccScarf != null) _miAccScarf.Checked = (_accessory == CatAccessory.Scarf);
            if (_miAccShades != null) _miAccShades.Checked = (_accessory == CatAccessory.Sunglasses);
            if (_miAccBow != null) _miAccBow.Checked = (_accessory == CatAccessory.PinkBow);
        }

        private void UpdateBuiltInSkinChecks()
        {
            bool builtIn = (_customSkin == null);
            if (_miSiamese != null) _miSiamese.Checked = builtIn && (_skin == CatSkin.Siamese);
            if (_miDarkTabby != null) _miDarkTabby.Checked = builtIn && (_skin == CatSkin.DarkTabby);
        }

        private void OnTrayClick(object sender, MouseEventArgs e)
        {
            if (e.Button == MouseButtons.Left)
            {
                OpenSettingsWindow();
            }
        }

        private void SetSkin(CatSkin s)
        {
            CustomSkinPack oldCustom = _customSkin;
            _customSkin = null;
            _savedCustomSkinName = null;
            _skin = s;
            _forceRender = true;
            InvalidatePaperCatSnapshot();
            ResetLiquidAndCrushState();
            if (_partnerCat != null) _partnerCat.MarkDirty();
            UpdateBuiltInSkinChecks();
            RebuildCustomSkinsMenu();
            Icon old = _tray.Icon;
            _tray.Icon = CatRenderer.CreateTrayIcon(_skin);
            if (old != null) old.Dispose();
            SaveSettings();
            NotifySettingsForm();
            if (oldCustom != null) oldCustom.Dispose();
            TrimWorkingSet();
        }

        private void UpdatePersonalityChecks()
        {
            if (_miPersAloof != null) _miPersAloof.Checked = (_personality == CatPersonality.Aloof);
            if (_miPersCurious != null) _miPersCurious.Checked = (_personality == CatPersonality.Curious);
            if (_miPersClingy != null) _miPersClingy.Checked = (_personality == CatPersonality.Clingy);
            if (_miPersLazy != null) _miPersLazy.Checked = (_personality == CatPersonality.Lazy);
            if (_miPersChaotic != null) _miPersChaotic.Checked = (_personality == CatPersonality.Chaotic);
        }

        private void SetPersonality(CatPersonality p)
        {
            _personality = p;
            _shooPhase = 0;
            _pouncePhase = 0;
            _pounceArcLift = 0f;
            _pounceTeaseAccum = 0f;
            _moodIgnoreTimer = 0f;
            _chasePendingTime = 0f;
            _wasCursorOnCat = false;
            _zoomiesCooldown = 5.5f;
            _zoomiesActiveTimer = 0f;
            _isExhausted = false;
            _stamina = Math.Max(_stamina, 0.7f);
            RollAllBehaviorBudgets();
            UpdatePersonalityChecks();
            // Signature preview reaction so user feels the personality immediately
            if (p == CatPersonality.Aloof)
            {
                _aloofRejectPet = true;
                _isChasing = false;
                TriggerState(CatState.Sit, 1.4f);
            }
            else if (p == CatPersonality.Clingy)
            {
                TriggerState(CatState.Purr, 1.5f);
                if (_soundEnabled) CatSound.PlayPurr();
            }
            else if (p == CatPersonality.Lazy)
            {
                _isChasing = false;
                TriggerState(CatState.LieDown, 1.8f);
            }
            else if (p == CatPersonality.Chaotic)
            {
                _rollVel = 560f;
                TriggerState(CatState.Roll, 0.85f);
            }
            else
            {
                TriggerState(CatState.WakeUp, 0.55f);
            }
            _forceRender = true;
            SaveSettings();
            NotifySettingsForm();
        }

        private void SetFollowMode(FollowMode mode)
        {
            _followMode = mode;
            if (mode == FollowMode.InstantLock) _shooPhase = 0;
            _forceRender = true;
            SaveSettings();
            NotifySettingsForm();
        }

        private void SetScale(float sc, bool save)
        {
            _scale = Math.Max(0.50f, Math.Min(1.50f, sc));
            if (_shooPhase != 0 || _selfPlayMode || _perchPhase != 0)
            {
                Rectangle wa;
                if (_hasLockedWorkArea)
                {
                    wa = _lockedWorkArea;
                }
                else
                {
                    Native.POINT cur;
                    Native.GetCursorPos(out cur);
                    wa = GetWorkAreaFast(cur);
                }
                ReclampActiveTargets(wa, false);
            }
            _forceRender = true;
            if (_partnerCat != null) _partnerCat.MarkDirty();
            if (save) SaveSettings();
        }

        private bool IsStartupEnabled()
        {
            try
            {
                using (RegistryKey key = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Run", false))
                {
                    return key != null && key.GetValue("CatCursor") != null;
                }
            }
            catch { return false; }
        }

        private void ToggleStartup()
        {
            try
            {
                using (RegistryKey key = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Run", true))
                {
                    if (key == null) return;
                    if (IsStartupEnabled())
                    {
                        key.DeleteValue("CatCursor", false);
                    }
                    else
                    {
                        key.SetValue("CatCursor", "\"" + Application.ExecutablePath + "\"");
                    }
                }
            }
            catch { }
        }

        // =====================================================================
        // SettingsForm UI Bridge (Clean internal getters/setters)
        // =====================================================================
        internal bool IsChinese { get { return _isChinese; } }
        internal bool HasUpdateAvailable { get { return _availableRelease != null && !string.IsNullOrEmpty(_availableRelease.TagName); } }
        internal bool IsUsingCustomSkin { get { return _customSkin != null; } }
        internal string ActiveCustomSkinName { get { return _customSkin != null ? _customSkin.Name : null; } }
        internal Bitmap ActiveCustomSkinFrame { get { return (_customSkin != null && _customSkin.Fallback != null && _customSkin.Fallback.Frames.Length > 0) ? _customSkin.Fallback.Frames[0] : null; } }
        internal CatSkin CurrentSkin { get { return _skin; } }
        internal CatAccessory CurrentAccessory { get { return _accessory; } }
        internal CatPersonality CurrentPersonality { get { return _personality; } }
        internal FollowMode CurrentFollowMode { get { return _followMode; } }
        internal float CurrentScale { get { return _scale; } }
        internal bool PerchEnabled { get { return _perchEnabled; } }
        internal bool ShooEnabled { get { return _shooEnabled; } }
        internal bool FullClickThrough { get { return _fullClickThrough; } }
        internal bool FatigueEnabled { get { return _fatigueEnabled; } }
        internal bool KeyboardEnabled { get { return _keyboardEnabled; } }
        internal bool SoundEnabled { get { return _soundEnabled; } }
        internal bool AutoHideFullscreen { get { return _autoHideFullscreen; } }
        internal bool ShowBones { get { return _showBones; } }
        internal bool DualCatEnabled { get { return _dualCatEnabled; } }
        internal int PartnerSkinOverride { get { return _partnerSkinOverride; } }
        internal bool IsPaused { get { return _paused; } }
        internal bool IsInSelfPlay { get { return _selfPlayMode; } }
        internal bool IsInCornerShoo { get { return _shooPhase != 0; } }

        internal System.Collections.Generic.List<CustomSkinEntry> GetDiscoveredSkins()
        {
            _discoveredSkins = CustomSkinPack.Discover(GetSkinsDir());
            return _discoveredSkins;
        }

        internal void SelectBuiltInSkinFromUi(CatSkin s) { SetSkin(s); }
        internal void SelectCustomSkinFromUi(CustomSkinEntry entry) { SelectCustomSkin(entry, false); }
        internal void SetAccessoryFromUi(CatAccessory acc) { SetAccessory(acc); }
        internal void SetScaleFromUi(float sc, bool save) { SetScale(sc, save); }
        internal void SetPersonalityFromUi(CatPersonality p) { SetPersonality(p); }
        internal void SetFollowModeFromUi(FollowMode m) { SetFollowMode(m); }
        internal void ImportSkinFromUi() { ImportSkinDialog(); }
        internal void CopyAiSkinPromptFromUi() { CopyAiSkinPrompt(); }
        internal void ShowAiSkinGuideFromUi() { ShowAiSkinGuide(); }
        internal void OpenSkinsFolderFromUi()
        {
            try
            {
                EnsureSkinsFolderWithReadme();
                Process.Start(new ProcessStartInfo(GetSkinsDir()) { UseShellExecute = true });
            }
            catch { }
        }

        internal void SetPerchEnabledFromUi(bool v)
        {
            _perchEnabled = v;
            if (!_perchEnabled)
            {
                if (_perchTravelMode != 0 && _perchTravelTargetWindow)
                {
                    if (_perchTravelMode == 3)
                    {
                        _windowAnchor.Detach();
                        _perchTravelMode = 0;
                        _perchTravelTargetWindow = false;
                        TriggerAnchorStepOffFall(false, IntPtr.Zero);
                    }
                    else
                    {
                        _windowAnchor.Detach();
                        _perchTravelTargetWindow = false;
                        Native.POINT cur;
                        Native.GetCursorPos(out cur);
                        Rectangle wa = GetWorkAreaFast(cur);
                        float catHalfW = 38f * _scale;
                        float tbMinX = wa.Left + catHalfW + 40f * _scale;
                        float tbMaxX = wa.Right - catHalfW - 40f * _scale;
                        _perchX = PickOrganicPerchX(tbMinX, tbMaxX);
                        _perchY = wa.Bottom - 34f * _scale;
                        LockWorkArea(wa);
                    }
                }
                else
                {
                    _perchPhase = 0;
                    _perchTravelMode = 0;
                    _perchTravelTargetWindow = false;
                    // Preserve _windowAnchor while user is in manual drag-to-drop solo standby!
                    if (!_selfPlayMode)
                    {
                        _windowAnchor.Detach();
                    }
                }
            }
            SaveSettings();
        }

        internal void SetShooEnabledFromUi(bool v)
        {
            _shooEnabled = v;
            if (!_shooEnabled && _shooPhase != 0) RecallFromCorner(false);
            SaveSettings();
        }

        internal void SetFullClickThroughFromUi(bool v)
        {
            _fullClickThrough = v;
            if (_fullClickThrough)
            {
                _scruffPending = false;
                _pressOwnedByCat = false;
                SetClickThrough(true);
            }
            if (_miClickThrough != null) _miClickThrough.Checked = _fullClickThrough;
            SaveSettings();
        }

        internal void SetFatigueEnabledFromUi(bool v)
        {
            _fatigueEnabled = v;
            if (!_fatigueEnabled) { _stamina = 1.0f; _isExhausted = false; }
            SaveSettings();
        }

        internal void SetKeyboardEnabledFromUi(bool v) { _keyboardEnabled = v; SaveSettings(); }
        internal void SetSoundEnabledFromUi(bool v)
        {
            _soundEnabled = v;
            if (_miMuteSound != null) _miMuteSound.Checked = !_soundEnabled;
            SaveSettings();
        }

        internal void SetAutoHideFullscreenFromUi(bool v)
        {
            _autoHideFullscreen = v;
            if (!_autoHideFullscreen && _hiddenForFullscreen)
            {
                _hiddenForFullscreen = false;
                ClearPendingInteractionQueues();
                Visible = !_paused;
                SyncPartnerVisibility();
                _forceRender = true;
            }
            SaveSettings();
        }

        internal void SetShowBonesFromUi(bool v) { _showBones = v; _forceRender = true; SaveSettings(); }

        internal void SetDualCatEnabledFromUi(bool v)
        {
            _dualCatEnabled = v;
            SyncPartnerVisibility();
            SaveSettings();
        }

        internal void SetPartnerSkinFromUi(int pid)
        {
            _partnerSkinOverride = pid;
            if (_partnerCat != null) _partnerCat.MarkDirty();
            SaveSettings();
        }

        internal bool IsStartupEnabledFromUi() { return IsStartupEnabled(); }
        internal bool IsGpuActive { get { return _gpuSdf != null && _gpuSdf.IsAvailable; } }

        internal void SetStartupEnabledFromUi(bool v)
        {
            if (IsStartupEnabled() != v) ToggleStartup();
        }

        internal void SetPausedFromUi(bool v)
        {
            if (_paused != v) ClearPendingInteractionQueues();
            _paused = v;
            if (_miPause != null) _miPause.Checked = _paused;
            Visible = !_paused && !_hiddenForFullscreen;
            SyncPartnerVisibility();
        }

        internal void SetLanguageFromUi(bool zh) { SetLanguage(zh); }

        internal void ToggleStandbyOrShooFromUi()
        {
            if (_selfPlayMode) ExitSelfPlayMode(true);
            else if (_shooPhase != 0) RecallFromCorner(true);
            else ShooToCorner();
        }

        internal string GetUpdateButtonLabelFromUi()
        {
            if (_availableRelease != null && !string.IsNullOrEmpty(_availableRelease.TagName))
                return T("升级到 " + _availableRelease.TagName, "Update to " + _availableRelease.TagName);
            return T("检查更新", "Check Updates");
        }

        internal void CheckUpdatesFromUi() { CheckForUpdates(false); }

        internal void TriggerDemoActionFromUi(int idx)
        {
            if (_paused)
            {
                SetPausedFromUi(false);
                NotifySettingsForm();
            }
            System.Threading.Interlocked.Exchange(ref _pendingLeftClick, 0);
            _demoSleepPending = false;
            if (_selfPlayMode) ExitSelfPlayMode(false);
            if (_shooPhase != 0) RecallFromCorner(false);
            switch (idx)
            {
                case 0: BeginPounceCrouch(true); break;
                case 1: TriggerState(CatState.Butterfly, 4.8f); break;
                case 2: TriggerState(CatState.Purr, 2.2f); if (_soundEnabled) CatSound.PlayPurr(); break;
                case 3: TriggerState(CatState.SpinAndFall, 2.8f); break;
                case 4: _rollVel = 540f; TriggerState(CatState.Roll, 1.4f); break;
                case 5: TriggerState(CatState.Meow, 1.25f); _meowBubbleTimer = 1.25f; if (_soundEnabled) CatSound.PlayMeow(_lastVolumeScalar, GetActiveMeowWav()); break;
                case 6: TriggerState(CatState.Stretch, 1.8f); break;
                case 7: TriggerState(CatState.Tired, 4.0f); break;
                case 8: _carrySwing = 0.65f; TriggerState(CatState.Carried, 2.6f); break;
                case 9: StartPerchNow(); break;
                case 10:
                    _isChasing = false;
                    _settlingCircle = false;
                    _perchPhase = 0;
                    _windowAnchor.Detach();
                    _catVx = 0f;
                    _catVy = 0f;
                    _demoSleepPending = true;
                    TriggerState(CatState.LieDown, 1.65f);
                    break;
                case 11: TriggerState(CatState.WakeUp, 0.9f); break;
            }
            _forceRender = true;
        }
    }
}
