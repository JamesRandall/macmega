import Foundation

/// MacMega's Top 25: what to look out on your shelves. It's a guide, not
/// a shop: each lights up when your own copy of it is in the library.
struct Classic: Identifiable, Hashable {
    let rank: Int
    let title: String
    let year: Int
    let developer: String
    let genre: String
    let blurb: String
    /// What else it's been called: elsewhere, or by its own cartridge.
    var also: [String] = []
    let hue: Double
    var pad = "a controller"
    var id: Int { rank }

    private static func plain(_ s: String) -> String { s.lowercased().replacingOccurrences(of: "&", with: "and").filter { $0.isLetter || $0.isNumber } }
    private static let byName: [String: Classic] = Dictionary(all.flatMap { c in ([c.title] + c.also).map { (plain($0), c) } }, uniquingKeysWith: { a, _ in a })

    /// By a file's name, or by what the cartridge calls itself.
    static func matching(title: String, header: String?) -> Classic? {
        byName[plain(title)] ?? header.flatMap { byName[plain($0)] }
    }

    static let all: [Classic] = [
        .init(rank: 1, title: "Sonic the Hedgehog 2", year: 1992, developer: "Sega Technical Institute", genre: "Platform", blurb: "Faster than the first, with a friend along for the ride and a chemical plant everybody remembers the music of.", also: ["SONIC THE HEDGEHOG 2"], hue: 0.60),
        .init(rank: 2, title: "Gunstar Heroes", year: 1993, developer: "Treasure", genre: "Run and gun", blurb: "Treasure’s first game, and it does things the console wasn’t supposed to. Mix two weapons, slide, throw people, and never stop.", hue: 0.03, pad: "two controllers"),
        .init(rank: 3, title: "Streets of Rage 2", year: 1992, developer: "Sega and Ancient", genre: "Beat ’em up", blurb: "A walk across town with your fists up, to the best club music that ever came out of an FM chip.", also: ["Bare Knuckle II", "STREETS OF RAGE II", "BARE KNUCKLE 2"], hue: 0.72, pad: "two controllers"),
        .init(rank: 4, title: "Phantasy Star IV", year: 1993, developer: "Sega", genre: "Role-playing", blurb: "The end of the Millennium, told in comic-book panels. Science fiction with swords in, and it never wastes your time.", also: ["Phantasy Star IV - The End of the Millennium", "Phantasy Star IV: The End of the Millennium", "PHANTASY STAR 4"], hue: 0.55),
        .init(rank: 5, title: "Sonic the Hedgehog 3", year: 1994, developer: "Sega Technical Institute", genre: "Platform", blurb: "Bigger levels, a new face who doesn’t like you, and a battery to remember how far you got.", also: ["SONIC THE HEDGEHOG 3"], hue: 0.52),
        .init(rank: 6, title: "Shining Force II", year: 1993, developer: "Sonic! Software Planning", genre: "Strategy", blurb: "Little armies, square by square, and a dozen friends you’d hate to lose. The one to start with.", also: ["SHINING FORCE 2"], hue: 0.13),
        .init(rank: 7, title: "Thunder Force IV", year: 1992, developer: "Technosoft", genre: "Shooter", blurb: "Skies ten layers deep, and guitars from a chip that had no business sounding like that. Lightening Force in America, spelt just so.", also: ["Lightening Force", "Lightening Force - Quest for the Darkstar", "THUNDER FORCE 4"], hue: 0.63),
        .init(rank: 8, title: "Castle of Illusion", year: 1990, developer: "Sega", genre: "Platform", blurb: "Mickey, a witch and a castle where every door’s a different dream. Gentle, handsome, and over too soon.", also: ["Castle of Illusion Starring Mickey Mouse", "CASTLE OF ILLUSION-STARRING MICKEY MOUSE"], hue: 0.80),
        .init(rank: 9, title: "Shinobi III", year: 1993, developer: "Sega", genre: "Action", blurb: "A ninja on a horse, then on a surfboard, and it’s all perfectly serious. Return of the Ninja Master.", also: ["Shinobi III - Return of the Ninja Master", "Shinobi III: Return of the Ninja Master", "The Super Shinobi II", "SHINOBI 3"], hue: 0.98),
        .init(rank: 10, title: "Castlevania: Bloodlines", year: 1994, developer: "Konami", genre: "Action", blurb: "Out of the castle and across Europe, with a whip or a spear. Water, mirrors and a leaning tower: Konami showing off. The New Generation, in Europe.", also: ["Castlevania - Bloodlines", "Castlevania - The New Generation", "CASTLEVANIA BLOODLINES", "Vampire Killer"], hue: 0.93),
        .init(rank: 11, title: "Contra: Hard Corps", year: 1994, developer: "Konami", genre: "Run and gun", blurb: "A bigger boss every thirty seconds, and you choose the way. One of you’s a wolf with sunglasses. Probotector in Europe.", also: ["Contra - Hard Corps", "CONTRA HARD CORPS", "Probotector", "Contra - The Hard Corps"], hue: 0.07, pad: "two controllers"),
        .init(rank: 12, title: "Comix Zone", year: 1995, developer: "Sega Technical Institute", genre: "Action", blurb: "An artist trapped in his own comic, fighting from panel to panel and tearing through the gutters.", hue: 0.16, pad: "a six-button pad"),
        .init(rank: 13, title: "Dynamite Headdy", year: 1994, developer: "Treasure", genre: "Platform", blurb: "A puppet who throws his head at things. Everything’s made of stage scenery, and none of it sits still.", hue: 0.11),
        .init(rank: 14, title: "Earthworm Jim", year: 1994, developer: "Shiny Entertainment", genre: "Platform", blurb: "A worm in a super suit, a flying cow, and animation nobody else could do.", also: ["EARTH WORM JIM"], hue: 0.30),
        .init(rank: 15, title: "ToeJam & Earl", year: 1991, developer: "Johnson Voorsanger Productions", genre: "Exploration", blurb: "Two funky aliens, a broken spaceship and a different Earth every time. Best with a friend, and no hurry at all.", also: ["TOE JAM & EARL", "ToeJam and Earl"], hue: 0.88, pad: "two controllers"),
        .init(rank: 16, title: "Street Fighter II: Special Champion Edition", year: 1993, developer: "Capcom", genre: "Fighting", blurb: "It came with a reason to buy a new pad: three punches on top, three kicks underneath.", also: ["Street Fighter II' - Special Champion Edition", "Street Fighter II - Special Champion Edition", "Street Fighter II' Plus - Champion Edition", "STREET FIGHTER2 DASH"], hue: 0.01, pad: "two six-button pads"),
        .init(rank: 17, title: "Aladdin", year: 1993, developer: "Virgin Games", genre: "Platform", blurb: "Drawn by Disney’s own animators, and it shows in every swish of the sword. And apples to throw.", also: ["Disney's Aladdin", "DISNEY'S ALADDIN"], hue: 0.09),
        .init(rank: 18, title: "Golden Axe", year: 1989, developer: "Sega", genre: "Beat ’em up", blurb: "Out of the arcade almost whole. Kick the little men for potions, steal somebody’s dragon, and mind the edge.", hue: 0.12, pad: "two controllers"),
        .init(rank: 19, title: "Rocket Knight Adventures", year: 1993, developer: "Konami", genre: "Platform", blurb: "An opossum in armour with a rocket on his back. One idea, played with beautifully for seven stages.", also: ["ROCKET KNIGHT ADVENTURES"], hue: 0.57),
        .init(rank: 20, title: "Ecco the Dolphin", year: 1992, developer: "Novotrade", genre: "Adventure", blurb: "Quiet, blue and beautiful, until it isn’t. It’s a good deal stranger and harder than it looks.", also: ["ECCO THE DOLPHIN", "Ecco"], hue: 0.53),
        .init(rank: 21, title: "Road Rash II", year: 1992, developer: "Electronic Arts", genre: "Racing", blurb: "A motorcycle race with chains. The second one has nitro, and room for a friend to knock off.", also: ["ROAD RASH 2"], hue: 0.05, pad: "two controllers"),
        .init(rank: 22, title: "Landstalker", year: 1992, developer: "Climax Entertainment", genre: "Action adventure", blurb: "Treasure hunting on the slant: a whole island of ledges, crates and shopkeepers you can get the better of.", also: ["Landstalker - The Treasures of King Nole", "LANDSTALKER"], hue: 0.36),
        .init(rank: 23, title: "The Story of Thor", year: 1994, developer: "Ancient", genre: "Action adventure", blurb: "Big, bright drawings, spirits to call from water, fire and shadow, and an orchestra. Beyond Oasis in America.", also: ["Beyond Oasis", "Story of Thor, The", "STORY OF THOR"], hue: 0.45),
        .init(rank: 24, title: "Micro Machines 2: Turbo Tournament", year: 1994, developer: "Supersonic Software", genre: "Racing", blurb: "Toy cars on the breakfast table. The cartridge had two more sockets on top, for four round one television; it’s two here.", also: ["Micro Machines 2 - Turbo Tournament", "Micro Machines - Turbo Tournament 96"], hue: 0.18, pad: "two controllers"),
        .init(rank: 25, title: "Alien Soldier", year: 1995, developer: "Treasure", genre: "Run and gun", blurb: "Bosses, one after another, for people who’ve already finished everything else. “For Mega Drivers custom”, says the title.", hue: 0.76),
    ]
}

/// A program that comes with MacMega.
struct Included: Identifiable {
    let file: String, title: String, detail: String, about: String, hue: Double
    var id: String { file }
    var url: URL? { AppSettings.resource("programs/\(file)") }
    static let all: [Included] = [
        .init(file: "Hello.asm", title: "Hello", detail: "Demo · 68000", about: "Dusk in two planes, scrolled line by line, balls made of sprites, and a tune on the FM chip that the Z80 plays.", hue: 0.62),
        .init(file: "Marbles.asm", title: "Marbles", detail: "Demo · Shadow and highlight", about: "Glass marbles on a floor that goes away into the distance, and a lamp to carry over them with the D-pad. B switches it off and on.", hue: 0.09),
        .init(file: "Comets.asm", title: "Comets", detail: "Game · 68000", about: "A small ship and a great many rocks. START to play, and A, B or C to fire. The best score’s kept in the cartridge.", hue: 0.98),
    ]
}
