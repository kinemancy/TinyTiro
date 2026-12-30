// TinyTiro design tokens — Swift/AppKit adapter.
// Generated from design/tokens.json (do not edit values by hand; edit tokens.json first).
// Primary: Apple Human Interface Guidelines (apple)
// Secondary (borrowed): Atlassian Design System (atlassian) for spacing, radius,
// breakpoints, grid, and motion.

import AppKit

enum TinyTiroDesign {
    // MARK: - Spacing [from atlassian] (px base 8, suffix = % of base)

    enum Spacing {
        static let base: CGFloat = 8
        static let s0: CGFloat = 0
        static let s025: CGFloat = 2
        static let s050: CGFloat = 4
        static let s075: CGFloat = 6
        static let s100: CGFloat = 8
        static let s150: CGFloat = 12
        static let s200: CGFloat = 16
        static let s250: CGFloat = 20
        static let s300: CGFloat = 24
        static let s400: CGFloat = 32
        static let s500: CGFloat = 40
        static let s600: CGFloat = 48
        static let s800: CGFloat = 64
        static let s1000: CGFloat = 80
    }

    // MARK: - Radius [from atlassian] (px)

    enum Radius {
        static let xsmall: CGFloat = 2
        static let small: CGFloat = 4
        static let medium: CGFloat = 6
        static let large: CGFloat = 8
        static let xlarge: CGFloat = 12
        static let xxlarge: CGFloat = 16
        static let full: CGFloat = 999
    }

    // MARK: - Typography [from apple] (pt)

    enum Typography {
        static let fontFamilySans = "SF"
        static let macosDefaultSize: CGFloat = 13
        static let macosMinimumSize: CGFloat = 10

        enum Size {
            static let body: CGFloat = 13
            static let caption: CGFloat = 10
        }

        enum Weight {
            static let regular: NSFont.Weight = .regular
            static let semibold: NSFont.Weight = .semibold
            static let bold: NSFont.Weight = .bold
        }

        static func font(size: CGFloat, weight: NSFont.Weight = Weight.regular) -> NSFont {
            .systemFont(ofSize: size, weight: weight)
        }
    }

    // MARK: - Breakpoints & grid [from atlassian] (px)

    enum Breakpoints {
        static let xxs: CGFloat = 320
        static let xs: CGFloat = 480
        static let s: CGFloat = 768
        static let m: CGFloat = 1024
        static let l: CGFloat = 1440
        static let xl: CGFloat = 1768
    }

    enum Grid {
        static let columns = 12
        static let gutter: CGFloat = 16
        static let margin: CGFloat = 32
        static let maxWidth: CGFloat = 1296
        static let narrowWidth: CGFloat = 864

        enum ByBreakpoint {
            static let xxs = (columns: 2, gutter: CGFloat(12), margin: CGFloat(16))
            static let xs = (columns: 6, gutter: CGFloat(12), margin: CGFloat(16))
            static let s = (columns: 6, gutter: CGFloat(12), margin: CGFloat(16))
            static let m = (columns: 12, gutter: CGFloat(16), margin: CGFloat(32))
            static let l = (columns: 12, gutter: CGFloat(16), margin: CGFloat(32))
            static let xl = (columns: 12, gutter: CGFloat(16), margin: CGFloat(32))
        }
    }

    // MARK: - Component sizes [from apple] (pt)

    enum Components {
        static let controlHeightDefault: CGFloat = 28
        static let controlHeightMin: CGFloat = 20
        static let paddingBezeled: CGFloat = 12
        static let paddingBezelLess: CGFloat = 24
    }

    // MARK: - Motion [from atlassian] (ms; reduced motion = off/instant)

    enum Motion {
        static let interactionMinMs: Double = 50
        static let interactionMaxMs: Double = 150
        static let transitionMinMs: Double = 150
        static let transitionMaxMs: Double = 400
        static let dropdownMs: Double = 150
        static let modalMs: Double = 250

        enum Easing {
            static let standard = "cubic-bezier(0, 0.4, 0, 1)"
            static let decelerate = "cubic-bezier(0.4, 0, 0, 1)"
            static let accelerate = "cubic-bezier(0.6, 0, 0.8, 0.6)"
            static let emphasized = "cubic-bezier(0.4, 1, 0.6, 1)"
        }

        static let reducedMotion = "off/instant"
    }
}
