using System.Reflection;

[assembly: AssemblyTitle("CatCursor")]
[assembly: AssemblyDescription("Native Windows Die-Cut Sticker Desktop Pet Cursor Companion")]
[assembly: AssemblyVersion(CatCursorApp.AppVersion.Current + ".0")]
[assembly: AssemblyFileVersion(CatCursorApp.AppVersion.Current + ".0")]

namespace CatCursorApp
{
    internal static class AppVersion
    {
        public const string Current = "0.0.10";
        public const string RepoOwner = "Duye0120";
        public const string RepoName = "cat-cursor";
    }
}
