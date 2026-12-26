// Shared domain enums for CatCursor

namespace CatCursorApp
{
    public enum CatSkin
    {
        Siamese = 0,
        DarkTabby = 1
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
        PounceLeap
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
