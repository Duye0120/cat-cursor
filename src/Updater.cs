using System;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Runtime.Serialization;
using System.Runtime.Serialization.Json;
using System.Text;

namespace CatCursorApp
{
    [DataContract]
    internal class GhReleaseDto
    {
        [DataMember(Name = "tag_name")] public string TagName { get; set; }
        [DataMember(Name = "body")] public string Body { get; set; }
        [DataMember(Name = "html_url")] public string HtmlUrl { get; set; }
        [DataMember(Name = "assets")] public GhAssetDto[] Assets { get; set; }
    }

    [DataContract]
    internal class GhAssetDto
    {
        [DataMember(Name = "name")] public string Name { get; set; }
        [DataMember(Name = "browser_download_url")] public string BrowserDownloadUrl { get; set; }
        [DataMember(Name = "url")] public string ApiUrl { get; set; }
        [DataMember(Name = "size")] public long Size { get; set; }
    }

    internal class ReleaseInfo
    {
        public string TagName;
        public string VersionText;
        public Version ParsedVersion;
        public string Notes;
        public string HtmlUrl;
        public string ExeDownloadUrl;
        public string ExeApiAssetUrl;
        public long ExeSize;
    }

    internal class UpdateCheckResult
    {
        public bool Success;
        public bool HasUpdate;
        public bool IsNotFound;
        public string ErrorMessage;
        public ReleaseInfo Latest;
    }

    internal static class Updater
    {
        private static void EnsureTls12()
        {
            try
            {
                // .NET Framework 4.x requires explicit TLS 1.2 (3072) for api.github.com
                ServicePointManager.SecurityProtocol |= (SecurityProtocolType)3072;
            }
            catch { }
        }

        public static Version ParseVersion(string raw)
        {
            if (string.IsNullOrEmpty(raw)) return new Version(0, 0, 0);
            string s = raw.Trim();
            if (s.StartsWith("v", StringComparison.OrdinalIgnoreCase)) s = s.Substring(1);
            int dash = s.IndexOf('-');
            if (dash > 0) s = s.Substring(0, dash);
            int plus = s.IndexOf('+');
            if (plus > 0) s = s.Substring(0, plus);

            string[] parts = s.Split('.');
            int major = 0, minor = 0, build = 0;
            if (parts.Length >= 1) int.TryParse(parts[0], out major);
            if (parts.Length >= 2) int.TryParse(parts[1], out minor);
            if (parts.Length >= 3) int.TryParse(parts[2], out build);
            return new Version(Math.Max(0, major), Math.Max(0, minor), Math.Max(0, build));
        }

        public static bool IsNewer(string latestTag, string currentVersion)
        {
            return ParseVersion(latestTag) > ParseVersion(currentVersion);
        }

        public static UpdateCheckResult CheckLatest(string githubToken)
        {
            UpdateCheckResult res = new UpdateCheckResult();
            EnsureTls12();
            try
            {
                string apiUrl = "https://api.github.com/repos/" + AppVersion.RepoOwner + "/" + AppVersion.RepoName + "/releases/latest";
                HttpWebRequest req = (HttpWebRequest)WebRequest.Create(apiUrl);
                req.Method = "GET";
                req.UserAgent = "CatCursor/" + AppVersion.Current;
                req.Accept = "application/vnd.github+json";
                req.Timeout = 10000;
                req.ReadWriteTimeout = 10000;
                if (!string.IsNullOrEmpty(githubToken))
                {
                    req.Headers["Authorization"] = "Bearer " + githubToken.Trim();
                }

                GhReleaseDto dto;
                using (HttpWebResponse resp = (HttpWebResponse)req.GetResponse())
                using (Stream stream = resp.GetResponseStream())
                {
                    DataContractJsonSerializer ser = new DataContractJsonSerializer(typeof(GhReleaseDto));
                    dto = ser.ReadObject(stream) as GhReleaseDto;
                }

                if (dto == null)
                {
                    res.ErrorMessage = "Invalid response from GitHub API.";
                    return res;
                }

                ReleaseInfo info = new ReleaseInfo();
                info.TagName = dto.TagName ?? "";
                info.VersionText = info.TagName.StartsWith("v", StringComparison.OrdinalIgnoreCase) ? info.TagName.Substring(1) : info.TagName;
                info.ParsedVersion = ParseVersion(info.TagName);
                info.Notes = dto.Body ?? "";
                info.HtmlUrl = dto.HtmlUrl ?? "";

                if (dto.Assets != null)
                {
                    for (int i = 0; i < dto.Assets.Length; i++)
                    {
                        GhAssetDto asset = dto.Assets[i];
                        if (asset == null) continue;
                        if (string.Equals(asset.Name, "CatCursor.exe", StringComparison.OrdinalIgnoreCase))
                        {
                            info.ExeDownloadUrl = asset.BrowserDownloadUrl ?? "";
                            info.ExeApiAssetUrl = asset.ApiUrl ?? "";
                            info.ExeSize = asset.Size;
                            break;
                        }
                    }
                }

                res.Success = true;
                res.Latest = info;
                res.HasUpdate = !string.IsNullOrEmpty(info.TagName) && IsNewer(info.TagName, AppVersion.Current);
                return res;
            }
            catch (WebException wex)
            {
                HttpWebResponse httpResp = wex.Response as HttpWebResponse;
                if (httpResp != null && httpResp.StatusCode == HttpStatusCode.NotFound)
                {
                    res.IsNotFound = true;
                    res.ErrorMessage = "404 Not Found";
                }
                else
                {
                    res.ErrorMessage = wex.Message;
                }
                return res;
            }
            catch (Exception ex)
            {
                res.ErrorMessage = ex.Message;
                return res;
            }
        }

        public static string DownloadAndStageExe(ReleaseInfo release, string githubToken, out string error)
        {
            error = null;
            EnsureTls12();
            if (release == null || (string.IsNullOrEmpty(release.ExeDownloadUrl) && string.IsNullOrEmpty(release.ExeApiAssetUrl)))
            {
                error = "Release does not contain CatCursor.exe asset.";
                return null;
            }

            string currentExe = Process.GetCurrentProcess().MainModule.FileName;
            string dir = Path.GetDirectoryName(currentExe);
            string stagedPath = Path.Combine(dir, "CatCursor.exe.new");

            try
            {
                bool useTokenApi = !string.IsNullOrEmpty(githubToken) && !string.IsNullOrEmpty(release.ExeApiAssetUrl);
                string downloadUrl = useTokenApi ? release.ExeApiAssetUrl : release.ExeDownloadUrl;

                HttpWebRequest req = (HttpWebRequest)WebRequest.Create(downloadUrl);
                req.Method = "GET";
                req.UserAgent = "CatCursor/" + AppVersion.Current;
                req.AllowAutoRedirect = true;
                req.Timeout = 30000;
                req.ReadWriteTimeout = 30000;
                if (useTokenApi)
                {
                    req.Accept = "application/octet-stream";
                    req.Headers["Authorization"] = "Bearer " + githubToken.Trim();
                }

                using (HttpWebResponse resp = (HttpWebResponse)req.GetResponse())
                using (Stream input = resp.GetResponseStream())
                using (FileStream output = new FileStream(stagedPath, FileMode.Create, FileAccess.Write, FileShare.None))
                {
                    byte[] buffer = new byte[16384];
                    int read;
                    while ((read = input.Read(buffer, 0, buffer.Length)) > 0)
                    {
                        output.Write(buffer, 0, read);
                    }
                }

                FileInfo fi = new FileInfo(stagedPath);
                if (!fi.Exists || fi.Length < 20480)
                {
                    try { File.Delete(stagedPath); } catch { }
                    error = "Downloaded file is unexpectedly small or incomplete.";
                    return null;
                }

                // Verify valid Windows PE header ('M','Z') so we never replace with an HTML error page
                byte[] magic = new byte[2];
                using (FileStream fs = new FileStream(stagedPath, FileMode.Open, FileAccess.Read, FileShare.Read))
                {
                    fs.Read(magic, 0, 2);
                }
                if (magic[0] != 0x4D || magic[1] != 0x5A)
                {
                    try { File.Delete(stagedPath); } catch { }
                    error = "Downloaded file is not a valid Windows executable.";
                    return null;
                }

                return stagedPath;
            }
            catch (Exception ex)
            {
                try { if (File.Exists(stagedPath)) File.Delete(stagedPath); } catch { }
                error = ex.Message;
                return null;
            }
        }

        public static void LaunchSwapAndRestart(string stagedExePath)
        {
            string currentExe = Process.GetCurrentProcess().MainModule.FileName;
            string backupExe = currentExe + ".bak";
            int pid = Process.GetCurrentProcess().Id;
            string scriptPath = Path.Combine(Path.GetTempPath(), "catcursor_update_" + pid + ".cmd");

            // Safe swap with automatic rollback if move fails; cleans up .bak and script itself
            string script =
                "@echo off\r\n" +
                "setlocal\r\n" +
                "set \"CUR=" + currentExe + "\"\r\n" +
                "set \"NEW=" + stagedExePath + "\"\r\n" +
                "set \"BAK=" + backupExe + "\"\r\n" +
                "for /L %%i in (1,1,40) do (\r\n" +
                "  tasklist /FI \"PID eq " + pid + "\" 2>NUL | find /I \"" + pid + "\" >NUL\r\n" +
                "  if errorlevel 1 goto :do_swap\r\n" +
                "  ping -n 1 -w 250 127.0.0.1 >NUL\r\n" +
                ")\r\n" +
                ":do_swap\r\n" +
                "ping -n 1 -w 200 127.0.0.1 >NUL\r\n" +
                "if exist \"%BAK%\" del /F /Q \"%BAK%\" >NUL 2>&1\r\n" +
                "move /Y \"%CUR%\" \"%BAK%\" >NUL 2>&1\r\n" +
                "if errorlevel 1 goto :fail\r\n" +
                "move /Y \"%NEW%\" \"%CUR%\" >NUL 2>&1\r\n" +
                "if errorlevel 1 (\r\n" +
                "  move /Y \"%BAK%\" \"%CUR%\" >NUL 2>&1\r\n" +
                "  goto :fail\r\n" +
                ")\r\n" +
                "start \"\" \"%CUR%\"\r\n" +
                "ping -n 2 -w 300 127.0.0.1 >NUL\r\n" +
                "if exist \"%BAK%\" del /F /Q \"%BAK%\" >NUL 2>&1\r\n" +
                ":fail\r\n" +
                "del /F /Q \"%~f0\" >NUL 2>&1\r\n";

            File.WriteAllText(scriptPath, script, Encoding.Default);

            ProcessStartInfo psi = new ProcessStartInfo("cmd.exe", "/C \"" + scriptPath + "\"");
            psi.WindowStyle = ProcessWindowStyle.Hidden;
            psi.CreateNoWindow = true;
            psi.UseShellExecute = false;
            Process.Start(psi);
        }

    }
}
