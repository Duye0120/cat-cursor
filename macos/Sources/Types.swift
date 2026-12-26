import Foundation

enum CatSkin: String, CaseIterable {
    case siamese
    case darkTabby
}

enum CatState {
    case idle
    case walk
    case run
    case sit
    case loading
    case lieDown
    case sleep
    case wakeUp
    case leftPaw
    case rightPaw
    case bothPaws
    case drag
    case roll
    case meow
    case purr
    case spinAndFall
    case stretch
    case typing
    case tired
    case pounceCrouch
    case pounceLeap
}

enum FollowMode: String {
    case yarnChase = "YarnChase"
    case snappy = "Snappy"
    case instantLock = "InstantLock"
    case chase = "Chase"
}

enum CatPersonality: String, CaseIterable {
    case curious = "Curious"
    case aloof = "Aloof"
    case clingy = "Clingy"
    case lazy = "Lazy"
    case chaotic = "Chaotic"
}
