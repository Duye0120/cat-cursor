namespace CatCursorApp
{
    // Legacy PartnerCatForm replaced by isomorphic CatOverlayForm(host) instance.
    // Retained purely as the shared skin-pairing resolver helper.
    internal static class PartnerCatForm
    {
        public static CatSkin ResolvePartnerSkin(CatSkin mainSkin, int overrideSkinIndex)
        {
            if (overrideSkinIndex >= 0 && overrideSkinIndex <= (int)CatSkin.DarkTabby)
                return (CatSkin)overrideSkinIndex;
            return (mainSkin == CatSkin.Siamese) ? CatSkin.DarkTabby : CatSkin.Siamese;
        }
    }
}
