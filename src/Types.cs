// Shared domain enums for CatCursor

namespace CatCursorApp
{
    public enum CatSkin
    {
        Black = 0,
        Orange = 1,
        Tuxedo = 2,
        Calico = 3,
        Siamese = 4,
        Smoke = 5,
        DarkTabby = 6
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
        Tired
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
}
