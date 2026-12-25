// Shared domain enums for CatCursor

namespace CatCursorApp
{
    public enum CatSkin
    {
        Black = 0,
        Orange = 1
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
        Typing
    }

    public enum FollowMode
    {
        InstantLock = 0,
        Snappy = 1,
        Chase = 2
    }
}
