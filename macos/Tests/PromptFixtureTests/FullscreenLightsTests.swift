import Testing
@testable import Ararat

@Test func fullscreenRequiresAllThreeStandardButtons() {
    typealias Button = FullscreenLights.Button
    let hidden = Button(hidden: true, alpha: 1, attached: true, sameWindow: true)
    let shown = Button(hidden: false, alpha: 1, attached: true, sameWindow: true)
    #expect(FullscreenLights.matches([hidden, hidden, hidden], fullscreen: false))
    #expect(FullscreenLights.matches([shown, shown, shown], fullscreen: true))
    for fullscreen in [false, true] {
        let expected = fullscreen ? shown : hidden
        #expect(!FullscreenLights.matches([expected, expected], fullscreen: fullscreen))
        #expect(!FullscreenLights.matches([expected, nil, expected], fullscreen: fullscreen))
        #expect(!FullscreenLights.matches([hidden, expected, shown], fullscreen: fullscreen))
        let detached = Button(hidden: !fullscreen, alpha: 1, attached: false, sameWindow: false)
        let transparent = Button(hidden: !fullscreen, alpha: 0, attached: true, sameWindow: true)
        #expect(!FullscreenLights.matches([expected, expected, detached], fullscreen: fullscreen))
        #expect(!FullscreenLights.matches([transparent, expected, expected], fullscreen: fullscreen))
    }
    let other = Button(hidden: true, alpha: 1, attached: true, sameWindow: false)
    #expect(!FullscreenLights.matches([hidden, other, hidden], fullscreen: false))
}
