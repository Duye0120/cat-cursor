// Shared domain enums for CatCursor

namespace CatCursorApp
{
    public enum CatSkin
    {
        Siamese = 0,
        DarkTabby = 1
    }

    public enum CatAccessory
    {
        None = 0,
        BellCollar = 1,
        Scarf = 2,
        Sunglasses = 3,
        PinkBow = 4,
        Tangerine = 5,
        Crown = 6,
        Headphones = 7
    }

    public enum CatState
    {
        Idle,
        Walk,
        Run,
        Sit,
        Loading,
        LieDown,
        Sleep,
        WakeUp,
        LeftPaw,
        RightPaw,
        BothPaws,
        Drag,
        Roll,
        Meow,
        Purr,
        SpinAndFall,
        Stretch,
        Typing,
        Tired,
        PounceCrouch,
        PounceLeap,
        Carried,
        Falling,
        WindowPeek,
        Butterfly,
        FlingAirborne,
        FlingLandCrouch,
        FlingAngryDash,
        FlingBite,
        LickTreat
    }

    public enum FollowMode
    {
        YarnChase = 0,
        Snappy = 1,
        InstantLock = 2,
        Chase = 3
    }

    public enum CatPersonality
    {
        Curious = 0,
        Aloof = 1,
        Clingy = 2,
        Lazy = 3,
        Chaotic = 4
    }

    public enum CatBedSkin
    {
        CloudCushion = 0,
        WoodTent = 1,
        FruitJelly = 2,
        CatTree = 3
    }

    public enum CatBedLayout
    {
        Auto = 0,
        Single = 1,
        Double = 2
    }
}
