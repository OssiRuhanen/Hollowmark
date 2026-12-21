//! Data definitions loaded from `content/`. World-specific nouns live in the
//! JSON files; the engine only knows generic verbs.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub type Bag = BTreeMap<String, u32>;

/// How much faster one gathers, crafts and builds while well fed by a cook's dish.
pub const WELL_FED: f32 = 1.3;
/// How much slower one works through a hangover, kept as a boon kind ("hangover").
pub const HANGOVER: f32 = 0.7;

/// The kinds of good a cook's dish or a brewer's drink does for some hours, as Valheim's foods:
/// kinds stack, the same kind does not. A dish of a kind one lacks is eaten first.
pub const BOONS: [&str; 5] = ["work", "sated", "vigour", "mend", "fight"];

pub fn boon_text(kind: &str) -> String {
    match kind {
        "work" => format!("gather, craft and build x{WELL_FED}"),
        "sated" => "hunger stands still".into(),
        "vigour" => "tire at half pace".into(),
        "mend" => "heal 2 more an hour".into(),
        "hangover" => format!("hungover, the gut churning: gather, craft and build x{HANGOVER}"),
        _ => "+1 to hit and harm in fights".into(),
    }
}

/// "tire at half pace for 8h; +1 to hit and harm in fights for 12h"
pub fn boons_text(boons: &Bag) -> String {
    boons.iter().map(|(k, h)| format!("{} for {h}h", boon_text(k))).collect::<Vec<_>>().join("; ")
}

/// Turned up while gathering one of `with`, by one at least `min_skill` in that gathering's skill:
/// `chance` an hour. Malachias foraged at 48 with nothing to forage beyond bones and water (Oct 26).
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Find {
    pub with: Vec<String>,
    pub min_skill: u32,
    pub chance: f32,
    /// Only to one carrying this tool (Velora's sea-silk pearl net, session 904).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tool: String,
    /// Only to one gathering by this skill, and `min_skill` is of it (seafaring: not a fisher's nets).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub skill: String,
}

/// What a document proves: whose deed (a character id), the deed in a few words, and its kind:
/// "theft" brands them a thief for a week, "faith" shakes the believers of a faith they lead.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Proof {
    pub against: String,
    pub deed: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kind: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ItemDef {
    pub name: String,
    pub kind: String,
    /// A document that names someone's deed: one carrying it may proclaim it where people gather.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<Proof>,
    /// A grandmaster's work's tier (1-3): the site lets it glow. Never in content.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub glow: u8,
    /// A rolled item's powers no other field holds yet (fire, resists, hp...): combat reads them.
    /// Never in content.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub mods: BTreeMap<String, i32>,
    /// Has a use beyond being goods (a lamp, a litter, a bird, picks): kept in the pack when the
    /// engine unpacks it at home. Worked out on load.
    #[serde(skip)]
    pub gear: bool,
    #[serde(default)]
    pub hunger: i32,
    #[serde(default)]
    pub thirst: i32,
    #[serde(default)]
    pub heal: i32,
    /// Carried by one spent with waking (living or dead), taken by itself: gives back so many hours awake.
    #[serde(default)]
    pub refreshes: i32,
    /// Health a dose takes when slipped into someone's food (poison verb).
    #[serde(default)]
    pub harm: i32,
    #[serde(default)]
    pub value: u32,
    /// Strength a weapon, armor or shield adds; the best of each kind counts.
    #[serde(default)]
    pub power: i32,
    /// A ship: carried by one who can handle it, it crosses sea lanes at its `work` pace; kept in a
    /// people's store, its wagons do.
    #[serde(default)]
    pub sails: bool,
    /// A tool that serves only one of this level at its skills (a ship: seafaring 15 sails a cog).
    #[serde(default)]
    pub handles: u32,
    /// Work speed a tool gives at its skills (all skills when none are named).
    #[serde(default)]
    pub work: f32,
    #[serde(default)]
    pub skills: Vec<String>,
    /// Chance that a use (a job for a tool, a fight for gear) breaks it.
    #[serde(default)]
    pub wear: f32,
    /// Share of a stack that rots each day (food).
    #[serde(default)]
    pub spoils: f32,
    /// Drawn fresh where it is found (water from a well): a settlement with a
    /// source of it does not store it.
    #[serde(default)]
    pub drawn: bool,
    /// How much one piece weighs in a pack (coins weigh nothing).
    #[serde(default = "one")]
    pub weight: u32,
    /// How heavy armor or a shield is to move and hide in (1-3): each point past one's
    /// might (actions::might) makes a thief likelier caught, a fighter miss more and a runner slower.
    #[serde(default)]
    pub bulk: u32,
    /// Room it adds to its carrier's pack (a handcart); the best one counts.
    #[serde(default)]
    pub carry: u32,
    /// Carried into a raid, it gets the raider over the walls: they count once,
    /// not three times. The raid uses one up.
    #[serde(default)]
    pub scales: bool,
    /// Carried into a raid, it batters the strongest wall a level down before the
    /// dice (a level-1 wall falls), win or lose. The raid uses one up.
    #[serde(default)]
    pub rams: bool,
    /// Rolled up in a raid, it shelters the raiders from the settlement's hired and raised
    /// guards: they count half. The raid uses one up.
    #[serde(default)]
    pub screens: bool,
    /// Hurled over the walls in a raid, it sets the gate burning: they count
    /// one time fewer (with a ladder, not at all). The raid uses one up.
    #[serde(default)]
    pub burns: bool,
    /// Ammo with poisoned heads: shot from the bow it fits, the first this many
    /// blows that land in a fight bite as a coated blade does (1d6 more, by the
    /// shooter's poisoning), with no coat spent (Brotherhood's proposal, session 1898).
    #[serde(default)]
    pub venom: u32,
    /// Carried by a thief, a faction's stockpile gives this many handfuls at
    /// once. Lost if the thief is caught.
    #[serde(default)]
    pub picks: u32,
    /// A fire pump: carried, or in the burning people's store, an hour of dousing counts this
    /// many hands, no water needed (Artefici's harbour pump, session 1639).
    #[serde(default)]
    pub pumps: u32,
    /// Thief's gloves: carried, one steals as if this many levels of stealing higher
    /// (hauls more, picks locks surer); a deed of stealth may wear them.
    #[serde(default)]
    pub deft: u32,
    /// A scent: dabbed on as one opens a talk, the best carried adds this to one's charisma
    /// in the persuasion roll, and that talk may wear it out.
    #[serde(default)]
    pub charm: i32,
    /// A small blade (a dagger, a stiletto): the only kind a backstab is struck with.
    #[serde(default)]
    pub light: bool,
    /// An instrument light enough for the road: carried by one who performs where the caravan's
    /// wagons stand, this many of its drovers watch and tip from its purse (Viihdyttäjä Aki's idea, session 976).
    #[serde(default)]
    pub drovers: u32,
    /// A reckoning tool: carried, it sets stall prices beside the caravan's, and once a day betters
    /// one caravan sale by this share in a hundred (the Brotherhood's Harbor Abacus, session 1097).
    #[serde(default)]
    pub haggle: u32,
    /// The skill a weapon is fought with (blades, axes, spears, archery, throwing).
    #[serde(default)]
    pub arm: String,
    /// Shoots or is thrown: strikes in the opening round, and is not reached while a friend stands in front.
    #[serde(default)]
    pub ranged: bool,
    /// A long weapon (a spear): strikes in the opening round with the bows.
    #[serde(default)]
    pub reach: bool,
    /// Held in both hands: no shield counts with it.
    #[serde(default)]
    pub two_hands: bool,
    /// Added to its wielder's guard (a sword turns blows).
    #[serde(default)]
    pub parry: i32,
    /// The share of the harm its blows deal that heals its wielder (Nagash's Mortis Blade).
    #[serde(default)]
    pub drains: f32,
    /// A rare thing a master turns up now and then while gathering something else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub found: Option<Find>,
    /// The one character (by id) whose hands it serves; in anyone else's it is dead weight.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub only: String,
    /// Its blows go through this much of the guard armor gives (a crossbow bolt, a stiletto).
    #[serde(default)]
    pub pierce: i32,
    /// Armor of so close a weave that bolts and stilettos go through none of it (sea-silk).
    #[serde(default)]
    pub tight: bool,
    /// Its blows hew through shields: the guard a shield gives counts nothing against it (an axe).
    #[serde(default)]
    pub hews: bool,
    /// Kept in a people's stockpile, only a thief with lockpicks robs it, and
    /// each picking breaks one.
    #[serde(default)]
    pub locks: bool,
    /// How hard the lock is to pick: it takes stealing and picks this much higher to open it as
    /// easily as a plain padlock. Stealing 24-38 opened every padlock 95% of the time (session 559).
    #[serde(default)]
    pub tumblers: u32,
    /// Carried, only a thief with lockpicks takes coins from one's pack, and
    /// each picking breaks one.
    #[serde(default)]
    pub coffer: bool,
    /// Carried, it feeds anyone of the bearer's people beside them with nothing of their own
    /// to eat: provisions for a band. The Pact would not vote a war without them (session 1012).
    #[serde(default)]
    pub mess: bool,
    /// Worn, it keeps this many coins from whoever beats and robs its bearer in a fight,
    /// unless they find it (its `wear` is the chance); found, it goes with the rest.
    #[serde(default)]
    pub belt: u32,
    /// Kept in a stockpile or a pack, it rings when a thief reaches in: this
    /// much more chance they are caught, even with nobody watching. Each attempt springs one.
    #[serde(default)]
    pub alarm: f32,
    /// Set in a stockpile, a home's stash or a pack, it springs on a thief who reaches in and
    /// does not spot it: this much harm, nothing taken. Spotted, the thief takes it.
    #[serde(default)]
    pub trap: f32,
    /// A trap that also gives the one it springs on a fever (a ward holds it off).
    #[serde(default)]
    pub curses: bool,
    /// A gift that springs on whoever is handed it and opens it unspotted: this much harm, a
    /// fever if it `curses`, and it is spent. Spotted, they keep it shut.
    #[serde(default)]
    pub opens: f32,
    /// A letter of amends: handed over or sent by bird, it is read and spent, and wins back this
    /// much of the reader's trust in its sender, up to a fair word (2), never friendship.
    #[serde(default)]
    pub amends: i32,
    /// A love token (a ring): it goes as a letter of amends does, but is kept, not spent, and wins
    /// trust up to fondness (4). Ilyra, Seraphine Voss and Mara each sought a marriage by oath and
    /// Ilyra wanted a courting bird, while no one had twisted a gold ring in 14 days (session 871).
    #[serde(default)]
    pub token: bool,
    /// A letter of credence: handed to one of another people, it is read and spent, and its
    /// unmasked bearer stands this much better among that people, up to trusted. The court path's
    /// first opening: four peoples were made for court and nothing on it opened (wake 1657).
    #[serde(default)]
    pub credence: f32,
    /// Its credence reaches past trusted to the inner circle (court 10, wake 1684): the Pact stood
    /// at court 5 with performers of 84-90 and its letters went to the market, as trusted was all
    /// they could win and what an envoy learns of a people's council needs the inner circle.
    #[serde(default)]
    pub embassy: bool,
    /// A treasure: kept in a people's store it adds its worth to their renown. Masterworks like the
    /// pearl coronet and the carved rood had no use but the caravan's price, and no master made them.
    #[serde(default)]
    pub treasure: bool,
    /// A relic: carried by one of a people or kept in its store, it adds this to their renown,
    /// so whoever takes Nagash's from him takes his fame (the user, Oct 29 2026).
    #[serde(default)]
    pub renown: u32,
    /// A relic there are many of, won at a far lord's contest or gift: a people's store buys it of its folk.
    #[serde(default)]
    pub prize: bool,
    /// How it shows on its bearer on the site's map: a style (cloth, leather, mail, scale, plate)
    /// and colours, "plate #18151b #8a1c1c"; a weapon only its colour (the user, Oct 30 2026:
    /// Raivo should wear Nagash's black armour).
    #[serde(default)]
    pub look: String,
    /// Carried, broken underfoot when one runs from a fight: this much more chance to get
    /// away. A getaway spends one.
    #[serde(default)]
    pub smoke: f32,
    /// A bola: carried, thrown as a fight with people opens at the foe likeliest to run; struck,
    /// they get away a third as often. A throw spends one.
    #[serde(default)]
    pub tangles: bool,
    /// Slipped into someone's food (poison verb), they sleep this many hours:
    /// they see nothing and a thief need fear only those awake.
    #[serde(default)]
    pub sleep: u64,
    /// The `sleep` works only on the dead, lit before them rather than eaten.
    #[serde(default)]
    pub stills: bool,
    /// A hollow-grip needle carried: a sleeping draught goes in by a prick, not food:
    /// half as often caught, and no clear head tastes it (Rufus's idea, session 1048).
    #[serde(default)]
    pub needle: bool,
    /// Coated on a blade, it bites only the dead, 2d6 a blow, and the living leave it unspent
    /// (Rufus invented "gravebane" six times in session 688, the valley at war with Vel).
    #[serde(default)]
    pub unbinds: bool,
    /// Coated on a blade, it lasts this many more landed blows.
    #[serde(default)]
    pub clings: u32,
    /// A master's treatise: carried, one below this level at its `skills` learns them twice as
    /// fast, as beside a master, and a job may wear it out (craft wake 796: masters worked alone).
    #[serde(default)]
    pub teaches: u32,
    /// Kept in a people's store at home, its treatises there teach each of them there as if carried,
    /// and never wear (Garrick's bookcase, craft wake 862: 15 treatises lay in stores, one carried).
    #[serde(default)]
    pub shelves: bool,
    /// Carried by a believer, they lead their faith whatever their devotion: their sermon's words enter its
    /// canon (the Tongueless Bell, world wake 1139, when one faith held all four peoples).
    #[serde(default)]
    pub voice: bool,
    /// Slipped into someone's drink (poison verb), their tongue runs loose this many hours:
    /// prying into them hardly fails and is never caught.
    #[serde(default)]
    pub loosens: u64,
    /// Drunk, leaves anyone drunk so many hours (tongue loose: prying into them hardly fails),
    /// then hungover (`HANGOVER`). The Brotherhood's kilju (proposal, session 799).
    #[serde(default)]
    pub drunk: u32,
    /// Carried, prying into someone succeeds this much likelier; a pry may wear it out.
    #[serde(default)]
    pub pries: f32,
    /// Carried, a pry that fails is never caught: one listens from the next room (Corvin Thorne's
    /// whisper-cord, session 934, a sleuth of stealth 8 caught at every miss).
    #[serde(default)]
    pub hushed: bool,
    /// Carried, taming a wild beast succeeds this much likelier; a try may wear it out.
    #[serde(default)]
    pub tames: f32,
    /// Carried, one's secret aim is kept in cipher: prying never finds it, unless drink loosens one's tongue.
    #[serde(default)]
    pub ciphers: bool,
    /// Kept in its people's store, their secret alliances and weddings are in cipher: prying and
    /// spying find them only with a cipher wheel in hand, or from a loosened tongue.
    #[serde(default)]
    pub seals: bool,
    /// Carried, it names the true hand behind a notice or bird's message under a counterfeit seal:
    /// Mara Quill wanted a scribe's proof of a parchment's maker (session 919).
    #[serde(default)]
    pub attests: bool,
    /// Carried, it brings down a bird another people sends from or to where its keeper stands, and
    /// the keeper reads the message before loosing it on (a falconer, against Mara Quill's seal, session 1051).
    #[serde(default)]
    pub hawks: bool,
    /// Slipped into someone's food (poison verb), it gives them a fever.
    #[serde(default)]
    pub fever: bool,
    /// Carried, it keeps off one fever, caught or slipped, and is used up.
    #[serde(default)]
    pub wards_fever: bool,
    /// Carried, it turns one dose slipped into one's food (poison, draught or fever) and is used up.
    #[serde(default)]
    pub wards_poison: bool,
    /// Carried, a drunkard takes it instead of the drink when the thirst comes: the craving
    /// passes without drunkenness, a blurted secret or a broken vow; used up.
    #[serde(default)]
    pub steadies: bool,
    /// Held under the nose of someone asleep here (tend), it wakes them and is used up.
    #[serde(default)]
    pub rouses: bool,
    /// Carried, a lullaby or pall sung here does not put one to sleep; that song spends one.
    #[serde(default)]
    pub stops_ears: bool,
    /// Carried, a war swarm loosed here does not sting one or drive one off.
    #[serde(default)]
    pub veils: bool,
    /// Carried, the living that lie in wait at a place (bandits, beasts) pass one over; worn by it.
    #[serde(default)]
    pub cloaks: bool,
    /// Carried while gathering at its `skills`, only (1 - this) of what one takes is drawn from
    /// the land's stock: smoked bees leave the brood and rebuild (Adanneon's smoker, session 925,
    /// when the wild comb was stripped and nine pressings failed for want of it).
    #[serde(default)]
    pub spares: f32,
    /// Carried, it reads the dregs an unseen poisoning leaves, so investigating can name the poisoner.
    #[serde(default)]
    pub assays: bool,
    /// Carried, a theft worked out also says where its goods lie now: the thief's pack or home.
    #[serde(default)]
    pub traces: bool,
    /// Carried by one exploring, it finds a fresh vein in country searched out, once the last is dug out.
    #[serde(default)]
    pub dowses: bool,
    /// Carried, explore levels it adds where old writing lies: ruins, barrows, crypts, abbeys, strongrooms.
    #[serde(default)]
    pub reads_ruins: u32,
    /// Carried, a ruin's old writing is copied onto this many parchments a sitting, never lost to wear.
    #[serde(default)]
    pub copies: u32,
    /// Carried when exploring a dark ruin searched out, its needle finds galleries below no one
    /// charted: this many finds wait there again for explore.
    #[serde(default)]
    pub delves: u32,
    /// Carried on a voyage, a sounding line reads the depths: counts as this many seafaring levels.
    #[serde(default)]
    pub sounds: u32,
    /// Carried by anyone at a place, or in the store of the people at home there, hives there keep their pace in winter.
    #[serde(default)]
    pub winters: bool,
    /// Carried by one exploring by night, its light shows faint trails: a hidden way at up to 95%,
    /// a hidden home at the full chance, not a quarter of it.
    #[serde(default)]
    pub trails: bool,
    /// Carried, it shows who stands at the places within this many hours' road and who comes this way.
    #[serde(default)]
    pub sees: u32,
    /// Left on the ground where the land's catch is gathered by its first skill, it draws this many
    /// of that catch onto the ground beside it each dawn, for whoever comes to lift it.
    #[serde(default)]
    pub fills: u32,
    /// Carried, minions holding a place who would fall on one let one pass instead, once.
    #[serde(default)]
    pub passes_hold: bool,
    /// The one people whose holds honour it (a toll-token bears its maker's mark); none: any.
    #[serde(default)]
    pub pass_of: Option<String>,
    /// Carried by a thief caught at a store or a pack, it is shown as leave to take:
    /// they walk off empty-handed but unpunished, and it is used up.
    #[serde(default)]
    pub excuses: bool,
    /// Handed to one held in a gaol, they file through the bars and slip out; used up.
    /// The gaolers take it off whoever is brought in carrying one.
    #[serde(default)]
    pub files_bars: bool,
    /// Kept in a stockpile or a pack, it bursts on a thief who takes from it unseen and does not
    /// spot it: they keep the take but are known as a thief for a week. Spotted, the thief takes it.
    #[serde(default)]
    pub stains: bool,
    /// Kept in a people's stockpile, a hoarding raider carries one off instead of the treasure
    /// (used up), and drops this percent of what it already hoards into the store; none: not a decoy.
    #[serde(default)]
    pub decoy: Option<u32>,
    /// A treasure map: whoever holds it at dawn (or their people's store) reads it, and a cache
    /// of this kind (loot.json `caches`) is laid down under guards for that people to dig up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart: Option<String>,
    /// A map of a hoard someone buried (state::Hoard): each is its own work, and its bearer may dig there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub marks: bool,
    /// Kept in a people's stockpile, the Old Wyrm carries it off for so many coins of its take
    /// (used up): the Brotherhood lost 21-27,000 coins a strike, its stealth masters (56) past
    /// every stealth recipe (40), while the Pact's scorpions drove it off (session 1102).
    #[serde(default)]
    pub gulls: u32,
    /// Kept in a people's stockpile, it counts what each member takes out less what each puts in,
    /// at the goods' worth, shown to the people at night; taken out, its count is wiped.
    #[serde(default)]
    pub tallies: bool,
    /// Carried, or kept in a people's stockpile, it names to the robbed whoever takes coins from it
    /// unseen, unless the thief spots it and takes it too.
    #[serde(default)]
    pub ledgers: bool,
    /// Carried, investigating unravels an unseen theft from one's own pack or people's store
    /// wherever one stands, not only where it was done (Mara Quill's ledger-lens, session 1006).
    #[serde(default)]
    pub audits: bool,
    /// Carried by a thief a stain bursts on, it washes the black off before anyone sees; used up.
    #[serde(default)]
    pub scrubs: bool,
    /// Kept in a stockpile, a home's stash or a pack, it hides this many of the dearest goods there
    /// from a thief, who finds only the rest; it is not spent.
    #[serde(default)]
    pub hides: u32,
    /// Thrown for coins (dice verb), the chance a throw wins; over a half they are loaded and may be spotted.
    #[serde(default)]
    pub dice: f32,
    /// Set on a stall or cried from a pack, it shows and sells as this item (paste for a cut
    /// garnet); the buyer finds what it is in their pack.
    #[serde(default)]
    pub passes_for: String,
    /// Carried by one of the living, the dead's blows land on them less and theirs
    /// bite the dead harder; a fight against the dead spends one.
    #[serde(default)]
    pub hallows: bool,
    /// Carried by one of the living, everyone on their side of a fight counts as hallowed.
    #[serde(default)]
    pub blesses: bool,
    /// Carried by one of the living, beasts' blows land on them less and theirs bite beasts
    /// harder; a fight with beasts spends one, unless it is a dog (a ward), which only wears.
    #[serde(default)]
    pub bane: bool,
    /// Cold iron carried by one of the living: turns trolls as `bane` turns beasts.
    #[serde(default)]
    pub steels: bool,
    /// Worked into a construction, one stands for this much of what it still wants
    /// (a timber frame for 24 plank) and weighs far less on the road there.
    #[serde(default)]
    pub stands_for: Bag,
    /// Eaten, a cook's dish does these kinds of good (`BOONS`) for so many hours.
    #[serde(default)]
    pub boons: Bag,
    /// Carried, the food in one's pack rots at a quarter the rate; each day it does, one is spent.
    #[serde(default)]
    pub keeps: bool,
    /// Kept in a people's store, each keeps this much of the store's food from rotting.
    #[serde(default)]
    pub stores: u32,
    /// Carried, it flies a message to anyone living in the valley, wherever they are (send verb); one is spent.
    #[serde(default)]
    pub sends: bool,
    /// Carried, a notice or a bird's message may go under another's name and seal; one is spent.
    #[serde(default)]
    pub forges: bool,
    /// Carried, it pays as one coin a piece when buying at stalls, packs and the caravan,
    /// before real coins; the seller gets the pieces, and a sharp eye rings them false.
    #[serde(default)]
    pub false_coin: bool,
    /// The coins a false piece passes for (0: one); a forged bill of exchange, 50 (craft wake 1135).
    #[serde(default)]
    pub face: u32,
    /// Carried, one may go masked as someone else (disguise verb); it is not spent.
    #[serde(default)]
    pub disguises: bool,
    /// Carried while masked as one of a people, their minions and their friends' take the
    /// wearer for one of that people and let them be (creatures::hold_fight).
    #[serde(default)]
    pub livery: bool,
    /// Carried by a thief, one is left in the take's place after an unseen theft, and word goes
    /// round of the thief by their mask's name, or by the token.
    #[serde(default)]
    pub calling: bool,
    /// Put on someone asleep or senseless (fetter verb), they cannot travel this many hours; one is spent.
    #[serde(default)]
    pub binds: u64,
    /// Burned as one preaches: one is spent, each hearer in a church is this many points likelier
    /// won, and each believer gives a coin more for every 5.
    #[serde(default)]
    pub incense: u32,
    /// Carried as one preaches away from a church, the sermon may still win over hearers, at half a church's odds.
    #[serde(default)]
    pub wayside: bool,
    /// Kept in the store of a people whose home holds a church, a sermon there wins this share more.
    #[serde(default)]
    pub nave: f64,
    /// Carried as one sings a ballad of someone: one is spent, and the ballad sways their name
    /// this much further, beside a great hall's pull.
    #[serde(default)]
    pub ballad: u32,
    /// Pressed hot on someone asleep or senseless (brand verb), all take them for a caught thief for a week.
    #[serde(default)]
    pub brands: bool,
    /// Carried, an hour asleep in it rests this many hours where no better bed is; the best counts,
    /// and each sleep in it may wear it out.
    #[serde(default)]
    pub beds: f32,
    /// Carried by a sleeper or anyone beside them, an hour asleep to its beat rests this many hours
    /// where no better bed is: a band sleeps well in the field. Each sleep by it may wear it.
    #[serde(default)]
    pub lulls: f32,
    /// Lit by a thief reaching into the sleeping Old Wyrm's hoard, its fumes keep it under: the
    /// chance it wakes falls by this share, and each lift spends one.
    #[serde(default)]
    pub drowses: f32,
    /// Carried by a hurt one resting or anyone beside them (a litter borne to shelter), each hour of
    /// rest mends this much more health; the best counts, and each rest on it may wear it out.
    #[serde(default)]
    pub mends: f32,
    /// Carried by a hurt traveller or one who walks the road with them, each hour on the road mends
    /// this much health, paid on arrival; each journey on it may wear it out (Ted's idea, session 1054).
    #[serde(default)]
    pub bears: f32,
    /// Carried by a sleeper, the chance it wakes them as a blade comes: the blow is no longer
    /// sure and they wake to fight, run or yield. Spent each time, or broken at `wear` if it has one.
    #[serde(default)]
    pub wakes: f32,
    /// Carried by one of the living, they gather by night at this pace, not half; the best
    /// counts, and each night's gathering may wear it out.
    #[serde(default)]
    pub lamp: f32,
    /// Carried by one performing, their show draws eyes off purses and plates as two shows.
    #[serde(default)]
    pub dazzles: bool,
    /// Carried, it serves as this station where none stands open (a camp kettle for a hearth).
    #[serde(default)]
    pub serves: Option<String>,
    /// Gear that counts only while one of these is carried too (arrows need a bow).
    #[serde(default)]
    pub with: Vec<String>,
    /// Livestock: kept in its people's store at home, in pens of this kind (sim::herds).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub herd: Option<HerdDef>,
}

/// A beast kept in a people's store: each dawn it eats from the store, gives its yield into a pen
/// at home for someone to gather by husbandry, and two or more may breed while the pens have room.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct HerdDef {
    /// The building kind that pens it.
    pub pen: String,
    /// Eaten from the store a dawn, a head (a quarter of a wheat); none, it grazes.
    #[serde(default)]
    pub eats: BTreeMap<String, f32>,
    /// Given into its pen a dawn, a head, while penned and fed (eggs, milk, fleece).
    #[serde(default)]
    pub gives: f32,
    /// Chance a dawn that a pair gains one more, while the pens have room.
    pub breed: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RecipeDef {
    pub inputs: Bag,
    pub outputs: Bag,
    pub hours: u32,
    pub skill: String,
    #[serde(default)]
    pub station: Option<String>,
    /// The level its station must stand at: better buildings, better troops (the user, Nov 8 2026).
    #[serde(default)]
    pub station_level: u32,
    #[serde(default)]
    pub min_skill: u32,
    /// Its people's rank on the path of its skill it needs (a path deepens with its buildings, the user, Nov 16 2026).
    #[serde(default)]
    pub path_rank: u32,
    #[serde(default)]
    pub creature: Option<String>,
    /// Only these species may make it (empty: anyone).
    #[serde(default)]
    pub species: Vec<String>,
    /// Only these peoples (faction ids) may make it (empty: anyone).
    #[serde(default)]
    pub factions: Vec<String>,
    /// Served at once: everyone here eats their fill and trusts the host more.
    #[serde(default)]
    pub feast: bool,
    /// A feast's guests rise from it with these kinds of good (`BOONS`) for so many hours.
    #[serde(default)]
    pub boons: Bag,
    /// A feast with drink: the guests (not the host) brawl, grow closer and sleep it off this many hours.
    #[serde(default)]
    pub drunk: u64,
    /// A feast whose drink loosens tongues: so many hours prying into a guest hardly fails.
    #[serde(default)]
    pub loosens: u64,
    /// A feast with a door: each guest pays the host so many coins (as far as their purse goes), twice in a great hall.
    #[serde(default)]
    pub admission: u32,
    /// A rite: it makes no goods but works on those here.
    #[serde(default)]
    pub rite: Option<RiteDef>,
    /// Sown: its outputs stand in the emptiest field of its station here, to be gathered, not in the pack.
    #[serde(default)]
    pub sows: bool,
    /// A sown recipe's manure: one of the item, taken by itself when at hand, adds this much to the
    /// field (no one manured a field in 14 days while its own recipe stood beside the plain sowing).
    #[serde(default)]
    pub boost: Bag,
}

impl RecipeDef {
    /// A drill makes nothing: its hours are practice (a pell hacked at a training yard).
    pub fn drill(&self) -> bool {
        self.outputs.is_empty() && self.rite.is_none() && !self.feast && self.creature.is_none()
    }
}

/// What a rite does to those here when it is done.
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct RiteDef {
    /// One's people's minions here fight this many percent stronger for `hours`.
    #[serde(default)]
    pub empower: u32,
    #[serde(default)]
    pub hours: u64,
    /// Health given back to one's people here, and their minions made whole.
    #[serde(default)]
    pub mend: f32,
    /// Every living enemy here takes a fever (a ward holds it off).
    #[serde(default)]
    pub curse: bool,
    /// A lullaby: everyone else here awake falls asleep this many hours.
    #[serde(default)]
    pub lull: u64,
    /// The lull is a light, not a song: wax in the ears does not keep it off.
    #[serde(default)]
    pub unheard: bool,
    /// A requiem: this many of other peoples' undead minions here crumble to bones, weakest first.
    #[serde(default)]
    pub lay: u32,
    /// The skill the wild dead laid are weighed against (none: devotion): a minstrel's dirge by
    /// performing (Corvin Shadeblade's grave-strung harp, session 973).
    #[serde(default)]
    pub by: String,
    /// Days no wild dead rise here after, whether or not any were laid (Raivo's knell rung over a
    /// grave-field, session 998); none: 7 days, and only where wild dead were laid.
    #[serde(default)]
    pub season: u64,
    /// An item that must be carried to work it, and is not spent.
    #[serde(default)]
    pub with: Option<String>,
    /// A carrion reek: the nearest two carrion-eating beasts within this many hours of road come here.
    #[serde(default)]
    pub lure: u64,
    /// A war swarm: everyone awake here not of one's people, save the veiled and the dead, is
    /// stung for this much health and runs down the nearest road, leaving what they were at.
    #[serde(default)]
    pub sting: f32,
    /// A battle hymn: one's people here awake hit this much surer and harder for `hours`.
    #[serde(default)]
    pub hearten: i32,
    /// A blight: this share of the wheat and flax standing in the fields here (gathered by farming) rots.
    #[serde(default)]
    pub blight: f32,
    /// Field-lamps (Adanneon's idea, session 1009): for this many days no blight takes in the fields here.
    #[serde(default)]
    pub ward: u64,
    /// Fire-baskets (session 1015): for this many days winter slows no source here.
    #[serde(default)]
    pub thaw: u64,
    /// Willing hands of the dead: every building here, whoever's, regains this much condition.
    #[serde(default)]
    pub renew: f32,
    /// A quickening: every field here (gathered by farming), whoever sowed it, grows this much, up to full.
    #[serde(default)]
    pub quicken: f32,
    /// A wordless vigil: everyone here awake held by a flaw, of any people, craves nothing and is
    /// sober; one sworn to master it counts this many hours of the vow kept. They trust the keeper.
    #[serde(default)]
    pub quiet: u32,
    /// A hymn-bell: everyone else here awake, any people, trusts the ringer this much more, and
    /// each hearer one more toward every hearer of another people.
    #[serde(default)]
    pub solace: i32,
    /// A ridge survey: searched-out country here holds this many finds again for explore.
    #[serde(default)]
    pub survey: u32,
    /// A dusk bell (Father Cain's, session 985): for this many hours one's people's store and
    /// sleepers here keep watch: a thief reaching in is likelier caught, and no lull puts them under.
    #[serde(default)]
    pub watch: u64,
    /// A route guide read out (Ted's and Roadman George's idea, session 991): one's people here
    /// awake learn what the reader last saw of every place: stock left, the ground, the stalls.
    #[serde(default)]
    pub brief: bool,
    /// A plague procession: every fever here breaks, and for this many days a sickening lord's
    /// breath passes over this place.
    #[serde(default)]
    pub cleanse: u64,
    /// Footwork drilled from a fencing manual (Nick's idea, session 1021): one's people here
    /// awake are this much harder to hit for `hours`.
    #[serde(default)]
    pub guard: i32,
    /// A hue and cry (craft wake 1150): every theft here this week by another people is named to
    /// one's people here awake, each of whom may seize the thief.
    #[serde(default)]
    pub cry: bool,
    /// A new quarry face (craft wake 1153): where stone is quarried, a face of so much more stone
    /// opens to any miner, spent once hewn. Keeps and walls stood unbuilt for want of 1,000 stone.
    #[serde(default)]
    pub seam: f32,
    /// A salvage cradle (Artefici's idea, world wake 1946): of every sunken cargo here that never
    /// refills and lies stripped (gathered by seafaring), this share is lifted onto the shore for
    /// anyone to gather, ship or none. The Drowned Carrack and the Prince's Argosy lay bare for 100
    /// sessions while the valley starved of iron and its pirates of prey.
    #[serde(default)]
    pub salvage: f32,
    /// A lord's bane (craft wake 1201): every wild creature here eats the bait and is sick this many
    /// hours, at half its health and half its blows' weight. Three lords kept their relics through
    /// 20 sessions without one band, while 1,166 nightshade lay in the peoples' stores.
    #[serde(default)]
    pub bane: u64,
    /// A drill that leaves its mark (trial, session 1980): all who eat at it are drilled bearers
    /// this many days, lifting 2 wounded a litter and falling on a wounded field's guards together,
    /// and get no boons or goodwill from it again until then. The Pact fed 15 litter drills a
    /// session to folk at full health and never carried one of the wounded.
    #[serde(default)]
    pub drill: u64,
}

impl RiteDef {
    pub fn lay_skill(&self) -> &str {
        if self.by.is_empty() { "devotion" } else { &self.by }
    }

    pub fn text(&self) -> String {
        let mut parts = vec![];
        if self.empower > 0 {
            parts.push(format!("your people's minions here fight {}% stronger for {}h", self.empower, self.hours));
        }
        if self.mend > 0.0 {
            parts.push(format!("your people here regain {:.0} health and their minions are made whole", self.mend));
        }
        if self.curse {
            parts.push("every living stranger here (not of your people or an ally), war or none, takes a fever, and their people and yours stand 10 lower".to_string());
        }
        if self.lull > 0 {
            parts.push(format!("everyone else here awake falls asleep {}h, seeing nothing while purses and stores lie open{}", self.lull, if self.unheard { ", wax in the ears or not" } else { "" }));
        }
        if self.lay > 0 {
            parts.push(format!("up to {} of the dead here, weakest first (other peoples' undead minions, and wild dead of strength up to your {}), crumble to bones on the ground, to be picked up and reburied beyond any summons; {}", self.lay, self.lay_skill(), if self.season > 0 { format!("no wild dead rise here for {} days, laid or not", self.season) } else { "where wild dead are laid none rise for 7 days".into() }));
        }
        if self.bane > 0 {
            parts.push(format!("every wild beast and lord here takes the bait and is sick {}h, fighting at half its health and half the weight of its blows: the hour for a band to fall on it", self.bane));
        }
        if self.lure > 0 {
            parts.push(format!("the nearest two carrion-eating beasts within {}h of road come here: onto the walls if this is a people's home, else to be hunted", self.lure));
        }
        if self.sting > 0.0 {
            parts.push(format!("everyone awake here not of your people, save the dead and any in a bee veil, is stung for {:.0} health and runs down a road out, leaving watch and work behind", self.sting));
        }
        if self.hearten > 0 {
            parts.push(format!("your people and band here awake, you too, fight {:+} to hit and on every blow for {}h, in a brawl, a raid, a hunt or a defence", self.hearten, self.hours));
        }
        if self.guard > 0 {
            parts.push(format!("your people and band here awake, you too, are {} harder to hit for {}h, in a brawl, a raid or a defence, a spear's long reach or not", self.guard, self.hours));
        }
        if self.blight > 0.0 {
            parts.push(format!("{:.0}% of the wheat and flax standing in the fields here rots, whoever sowed it", self.blight * 100.0));
        }
        if self.ward > 0 {
            parts.push(format!("for {} days no blight takes in the fields here, whoever would sow it: the rot burns off in the lamp-smoke", self.ward));
        }
        if self.thaw > 0 {
            parts.push(format!("for {} days winter slows nothing here, whoever's: fields, hives, herbs and game grow at full pace", self.thaw));
        }
        if self.renew > 0.0 {
            parts.push(format!("every building here, whoever's, is mended {:.0} points, unpaid and with no stone, and stands as if worked today", self.renew));
        }
        if self.quicken > 0.0 {
            parts.push(format!("every field here, whoever's, bare or blighted, grows {:.0} of its crop at once, up to full: a gift to a hungry people's farms, or a crop to sell", self.quicken));
        }
        if self.quiet > 0 {
            parts.push(format!("everyone here awake held by a flaw (greed, drink, fear, guilt), you too, any people, is stilled: no craving and no shaking, the drunk sober, and a vow to master it is kept {}h at once; they trust you more", self.quiet));
        }
        if self.solace > 0 {
            parts.push(format!("everyone else here awake, any people, shares the peace together: they trust you {:+} and each trusts the hearers of other peoples +1, a wake, a parley or a treaty's eve", self.solace));
        }
        if self.survey > 0 {
            parts.push(format!("searched-out country here shows {} trails no one charted: as many finds wait again for explore, a shorter road, a vein for miners or a lost cache, to whoever goes first", self.survey));
        }
        if self.watch > 0 {
            parts.push(format!("for {}h the watch keeps itself here: a thief reaching into your people's store or a pack of your people here is +{:.0}% likelier caught, sleeping or not, and no lullaby, smoke or hand of glory puts your people here under", self.watch, VIGIL * 100.0));
        }
        if self.seam > 0.0 {
            parts.push(format!("where stone is quarried, a fresh face of {:.0} stone opens beside the old, for any miner of any people to hew until it is spent", self.seam));
        }
        if self.salvage > 0.0 {
            parts.push(format!("at a wreck whose sunken cargo is stripped, {:.0}% of each spent cargo is lifted onto the shore, for anyone of any people to gather without a ship until it is spent", self.salvage * 100.0));
        }
        if self.cry {
            parts.push("every theft done here this week by another people is named, thief and take, to you and your people here awake, and any of you may seize the thief where a gaol stands".to_string());
        }
        if self.cleanse > 0 {
            parts.push(format!("every fever here, anyone's, breaks, and for {} days no fever breaks out here and a sickening lord's breath passes over: work it in a people's home, yours or one you are paid by", self.cleanse));
        }
        if self.brief {
            parts.push("your people here awake learn all you last saw of every place: how much stone, ore, wood or game is left there, what lies on the ground and what the stalls sell, so none of them hauls to a bare quarry on rumour".to_string());
        }
        if self.drill > 0 {
            parts.push(format!("the awake who eat at it are drilled bearers {} days (2 wounded a litter, a field's guards fought together), and get nothing more from it till then", self.drill));
        }
        parts.join("; ")
    }
}

/// How much likelier a dusk bell's vigil makes a thief caught.
pub const VIGIL: f64 = 0.3;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ResourceDef {
    pub item: String,
    #[serde(default)]
    pub stock: f32,
    pub max: f32,
    pub regen_per_day: f32,
    pub hours_per_unit: f32,
    pub skill: String,
    #[serde(default)]
    pub source: String,
    /// The land's own: only the people whose land the place is, and their allies, gather it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub held: bool,
    /// Gathered only with a tool of its skill in hand that one can handle: a ship at sea.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tool: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct BuildingDef {
    pub name: String,
    pub cost: Bag,
    pub work: u32,
    #[serde(default)]
    pub station: Option<String>,
    #[serde(default)]
    pub housing: u32,
    #[serde(default)]
    pub storage: u32,
    /// At its people's home, keeps this much of their store's food a level from rotting.
    #[serde(default)]
    pub stores: u32,
    #[serde(default)]
    pub defense: i32,
    #[serde(default)]
    pub minion_capacity: u32,
    /// Troops of a kind it keeps at its place, per level, on no wage: one fallen is replaced each
    /// dawn (the user, Nov 25 2026: the Citadel's minion room was worth nothing, rooms stood 10-20
    /// times past the troops kept, while its walls should lodge defenders of their own).
    #[serde(default)]
    pub garrison: Bag,
    /// Its people's minions take this many in a hundred less keep, a level (all such works
    /// together at most KEEP_CUT_MAX); the war path's ladder (Ossi, Nov 30 2026: deeper ranks
    /// make the troops one keeps cheaper).
    #[serde(default)]
    pub keep_cut: u32,
    /// Its people's minions fight this many in a hundred stronger, a level (together at most DRILLS_MAX).
    #[serde(default)]
    pub drills: u32,
    /// Its people besiege an enemy's home holding half its roads, not two in three (actions::sieges).
    #[serde(default)]
    pub besieges: bool,
    /// The kind of belief slot (founder, follower, enhancer) it opens in the faiths its people founded
    /// (state::belief_room; their player picks the belief, content/beliefs.json).
    #[serde(default)]
    pub belief: String,
    /// Its people may keep this many wagons more on the roads, a level (economy::wagons_max).
    #[serde(default)]
    pub wagons: u32,
    /// Its people's wagons go as if this much more speed were fitted, a level (economy::step).
    #[serde(default)]
    pub wagon_speed: u32,
    /// Every wagon of its people rides with this many guards more, a level (economy::guards).
    #[serde(default)]
    pub wagon_guards: u32,
    /// Its people's toll is paid on coming into any place of their land, not only home and watch posts.
    #[serde(default)]
    pub tolls: bool,
    /// Its people's makers roll gear as if this many levels more skilled, a level (at most FINESSE_MAX,
    /// never to a grandmaster's 100).
    #[serde(default)]
    pub finesse: u32,
    /// What a deep court or shadow work does for its people, a level, by power (Ossi, Nov 30 2026: deep ranks
    /// make the levers a people has better): standings, seals, guarantee, loyalty, slander, smuggles,
    /// sleepers, forges, poach (state::power).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub powers: BTreeMap<String, u32>,
    #[serde(default)]
    pub resource: Option<ResourceDef>,
    /// Buildings that must already stand at the place (a replacing building counts).
    #[serde(default)]
    pub requires: Vec<String>,
    /// Only where the land itself yields this item (a stone pit on a quarry).
    #[serde(default)]
    pub needs_land: Option<String>,
    /// Building skill level needed to lay the foundations; anyone may help after.
    #[serde(default)]
    pub min_skill: u32,
    /// Plots a wall adds to its place. Walls take no plot; every other building takes one.
    #[serde(default)]
    pub plots: u32,
    /// The building this one replaces when finished (stone wall -> palisade).
    #[serde(default)]
    pub replaces: Option<String>,
    /// The path it deepens (content/paths.json): each level of it adds one to its people's rank there.
    #[serde(default)]
    pub path: Option<String>,
    /// Its people's rank on its path it needs to be laid.
    #[serde(default)]
    pub path_rank: u32,
    /// Ranks on its path each level counts (0: one). A great work counts 5 a level, so the
    /// glut of stone, planks, wheat and fish has a late sink worth raising (the user, Nov 17 2026).
    #[serde(default)]
    pub ranks: u32,
    /// Highest level it rises to (0: MAX_LEVEL); a path's hall rises on and on, each level dearer.
    #[serde(default)]
    pub max_level: u32,
    #[serde(default)]
    pub note: String,
    /// Only these species may raise it (empty: anyone).
    #[serde(default)]
    pub species: Vec<String>,
    /// Only these peoples (faction ids) may raise it (empty: anyone).
    #[serde(default)]
    pub factions: Vec<String>,
    /// Its faction's minions may be sent their leash from here, as from home.
    #[serde(default)]
    pub anchor: bool,
    /// While its faction's minions hold the place, the land is the dead's (see actions::dead_land).
    #[serde(default)]
    pub blights: bool,
    /// Its people at its place, and their store there, are unseen by outsiders (World::hideout).
    #[serde(default)]
    pub hides: bool,
    /// A market where it stands buys stolen goods at full worth, a fifth to its people (actions::fence).
    #[serde(default)]
    pub fence: bool,
    /// Its people see its place and the places a road away, at night and on the mirror (World::watched).
    #[serde(default)]
    pub sight: bool,
    /// A gaol: one caught stealing at its place who cannot slip away is held this many hours,
    /// and this many more for every coin of what they reached for, up to the most.
    #[serde(default)]
    pub gaol: u64,
    /// A reeve's office: its people's minions holding its place (guarding it, at home) keep the
    /// peace for everyone there: they watch every purse, stall and store and stand with whoever
    /// is set upon unprovoked (the Marevanti League's proposal, Nov 11 2026).
    #[serde(default)]
    pub watch: bool,
    #[serde(default)]
    pub gaol_per_coin: u64,
    #[serde(default)]
    pub gaol_max: u64,
    /// Coins anyone there may pay its people to free one held in it, and more a coin of the theft.
    #[serde(default)]
    pub bail: u32,
    #[serde(default)]
    pub bail_per_coin: u32,
    /// Standing at a place (above half), it rings a storm's surge in time: the buildings there
    /// take half its harm and none blows down (Artefici's surge alarm, wake 1762).
    #[serde(default)]
    pub storm_ward: bool,
    /// A fire-main: standing at a place (above half), each hour of dousing a fire there counts
    /// this many, as a pump does that none can carry off (Artefici's idea, wake 1886).
    #[serde(default)]
    pub pumps: u32,
    /// One who attacks a non-enemy at its place and loses is held as for a theft of this worth;
    /// a fight's fallen taken captive here by its people, as for this.
    #[serde(default)]
    pub assault: u32,
    #[serde(default)]
    pub captive: u32,
    /// A home: one of its people may hold it as their own and keep this much weight a level in it.
    #[serde(default)]
    pub stash: u32,
    /// A pen: this many head a level of the livestock penned in it, at its people's home.
    #[serde(default)]
    pub pens: u32,
    /// Vats: at its people's home it works these recipes by itself each dawn, this many times a
    /// level, from their store into their store (bark-tanning vats).
    #[serde(default)]
    pub cures: Bag,
    /// A performance, ballad or sermon here carries this many times as far (a great hall, a cathedral).
    #[serde(default)]
    pub sway: f32,
    /// A stage: a stranger moved by a show here talks freely this many hours (actions perform).
    #[serde(default)]
    pub loosens: u64,
    /// A market court: each sale from another's stall or pack at its place pays it its fee.
    #[serde(default)]
    pub rent: bool,
    /// A scour-gate's berths: each level standing draws the merchant fleets once more as often,
    /// to its harbour before any other, to lie this many days longer a level; its people take a
    /// tenth of what outsiders sell the fleet there (Artefici's idea, Nov 18 2026).
    #[serde(default)]
    pub berths: u32,
    /// Its people see every other people's open motions, who put them and how the ballots stand.
    #[serde(default)]
    pub councils: bool,
    /// Its people each keep this many findings, not INTEL; and pry and spy anywhere this much likelier.
    #[serde(default)]
    pub archive: usize,
    #[serde(default)]
    pub insight: f64,
    /// Its wrights keep this many of its people's common buildings a level each dawn without
    /// the treasury's coin, the dearest first (economy::keep).
    #[serde(default)]
    pub keeps: u32,
    /// Standing, it adds this to its people's renown, again for each level.
    #[serde(default)]
    pub renown: u32,
    /// Its people may seal others' treaties: each side pays this at signing, and one who breaks
    /// a sealed treaty forfeits ten times it to them and has it counted twice against their word.
    #[serde(default)]
    pub notary: u32,
    /// A counting house: debts owed its owner (all its people, held in common) that fall due
    /// unpaid are taken from the debtor's purse, pack and chest, as much as they hold.
    #[serde(default)]
    pub collects: bool,
    /// At its people's home, quivers of crossbow bolts from their store it shoots a round, a level,
    /// at the Old Wyrm when it swoops (wyrm::volleys).
    #[serde(default)]
    pub skyward: u32,
    /// A harbour: the caravan's boats put in here too, selling and buying from its purse, and
    /// sea lanes open to the port and every other harbour (the Marevanti League's proposal, session 1416).
    #[serde(default)]
    pub harbour: bool,
    /// A caravanserai: the caravan's factors put in here whenever its boats come, buying and
    /// selling as at a harbour, with no sea lane (wake 1983: the caravan came only by sea, so the
    /// inland homes never saw it at their door, and no caravanserai was ever raised).
    #[serde(default)]
    pub yard: bool,
}

impl BuildingDef {
    /// Housing, minion space and storage add up; a second oven, well,
    /// palisade or watchtower at the same place adds nothing.
    pub fn stacks(&self) -> bool {
        self.housing > 0 || self.minion_capacity > 0 || self.storage > 0 || self.pens > 0
    }

    /// Whether a higher level gives anything: Severine raised a bone shrine to level 3,
    /// and a shrine does the same at every level (lab).
    pub fn levels(&self) -> bool {
        self.stacks() || self.defense > 0 || self.plots > 0 || self.station.is_some() || self.resource.is_some() || self.path.is_some()
    }

    pub fn top_level(&self) -> u32 {
        if self.max_level > 0 { self.max_level } else { crate::state::MAX_LEVEL }
    }

    /// Walls and defences serve the whole place, so they are never one's own: Cerys laid
    /// Ashford's stone wall for herself, it took only what was carried, and five people's
    /// work on its 763 stone failed eight times in a session (session 291).
    /// So are a path's rank buildings, whose levels are their whole people's rank: Artefici laid
    /// the chandlers' hall as his own, it took only carried comb, and 557 of it waited while the
    /// League's store held 2,360 and he gathered an apiary of 6 (uptake wake 2283).
    pub fn common(&self) -> bool {
        self.plots > 0 || self.defense > 0 || self.path_rank > 0
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PlaceDef {
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub kind: String,
    pub description: String,
    #[serde(default)]
    pub resources: Vec<ResourceDef>,
    #[serde(default)]
    pub buildings: Vec<String>,
    #[serde(default = "default_plots")]
    pub plots: u32,
    /// Unknown until someone explores into it from a neighbouring place.
    #[serde(default)]
    pub hidden: bool,
    /// No law reaches it: a theft or poisoning here leaves no clue to investigate (a players'
    /// proposal, session 663: Smugglers' Stair, the one place where everything goes).
    #[serde(default)]
    pub lawless: bool,
    /// Where a sated wyrm's hoard washes out, a little each dawn (wyrm::seep).
    #[serde(default)]
    pub seep: bool,
}

pub fn default_plots() -> u32 {
    6
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FactionDef {
    pub name: String,
    pub home: String,
    pub governance: String,
    pub governance_note: String,
    #[serde(default)]
    pub hostile: Vec<String>,
    #[serde(default)]
    pub treasury: u32,
    #[serde(default)]
    pub stockpile: Bag,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CharacterDef {
    pub name: String,
    pub faction: String,
    pub species: String,
    pub place: String,
    pub persona: String,
    pub seed_goal: String,
    #[serde(default)]
    pub skills: BTreeMap<String, u32>,
    #[serde(default)]
    pub coins: u32,
    #[serde(default)]
    pub inventory: Bag,
    #[serde(default)]
    pub leader: bool,
    #[serde(default)]
    pub flaw: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SpeciesDef {
    pub needs: bool,
    /// What calling a fallen one's spirit back costs at their people's home (empty: death is final).
    #[serde(default)]
    pub returns: Bag,
    /// Kinds of place that are this species' own ground: only its buildings rise there (the Necropolis).
    #[serde(default)]
    pub grounds: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CreatureDef {
    pub name: String,
    pub strength: i32,
    pub carry: u32,
    pub gather_rate: f32,
    /// Hours from home a minion may be sent at most (0: no limit).
    #[serde(default)]
    pub leash: u64,
    /// What a fallen minion leaves on the ground.
    #[serde(default)]
    pub remains: Bag,
    /// Taken each dawn from whoever commands it, or else from its people's
    /// stores; unpaid, it leaves.
    #[serde(default, skip_serializing_if = "Bag::is_empty")]
    pub upkeep: Bag,
    /// Other keep it takes as well: meat that keeps for raw meat, which rots a fifth a day.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub upkeep_or: Vec<Bag>,
    /// Raised from the dead: hallowed salt keeps it off.
    #[serde(default)]
    pub undead: bool,
    /// The gathering skills it has the wits for (a hound hunts; the mindless dead dig, quarry,
    /// cut wood and forage); none listed, any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gathers: Option<Vec<String>>,
    /// Ridden by its tamer who carries `saddle`: so many times as fast as walking (a bear 2).
    #[serde(default)]
    pub rides: f32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub saddle: String,
    /// Its eye against thieves while guarding its people's home (0: a common guard's, 25). The war
    /// path's lance-sergeant went unsworn 20 sessions at the Brotherhood's war 15, its store robbed
    /// of nine relics, while any guard watched alike (craft wake 1717).
    #[serde(default)]
    pub watch: u32,
}

impl CreatureDef {
    /// Its eye against thieves on guard at home.
    pub fn eye(&self) -> u32 {
        if self.watch > 0 { self.watch } else { 25 }
    }
    pub fn can_gather(&self, skill: &str) -> bool {
        self.gathers.as_ref().is_none_or(|g| g.iter().any(|s| s == skill))
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct StartCreature {
    pub kind: String,
    pub faction: String,
    pub place: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WorldDef {
    pub name: String,
    pub start_hour: u64,
    pub places: BTreeMap<String, PlaceDef>,
    pub routes: Vec<(String, String)>,
    pub factions: BTreeMap<String, FactionDef>,
    pub species: BTreeMap<String, SpeciesDef>,
    pub characters: BTreeMap<String, CharacterDef>,
    pub creatures: BTreeMap<String, CreatureDef>,
    #[serde(default)]
    pub start_creatures: Vec<StartCreature>,
    /// What a newcomer carries on arrival; a new faction's stockpile starts with one more of each.
    #[serde(default)]
    pub provisions: Bag,
    /// What calling back a player's fallen character costs once their player asks (empty: never).
    #[serde(default)]
    pub resurrection: Bag,
    /// The place whose gods raise those asked back, once enough is offered there.
    #[serde(default)]
    pub altar: String,
    /// What grows slower in winter.
    #[serde(default)]
    pub winter: Winter,
    #[serde(default)]
    pub weather: Weather,
}

/// Storms (the Brotherhood of Thieves' proposal, Nov 12 2026: more bad weather, and low
/// buildings that break down). On a dawn, by its season's chance, one blows over a place and
/// those a road from it.
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct Weather {
    /// One a season, spring first.
    #[serde(default)]
    pub storms: Vec<Storm>,
    /// Condition a building of plank and wood loses; one built mostly of `sturdy` loses a third.
    #[serde(default)]
    pub harm: f32,
    #[serde(default)]
    pub sturdy: Vec<String>,
    /// Sources worked by these skills lose half their standing stock.
    #[serde(default)]
    pub flattens: Vec<String>,
    /// A flimsy building of at most this much work, battered to nothing, blows down.
    #[serde(default)]
    pub blows_down: u32,
    #[serde(default)]
    pub fire: Fire,
}

/// A fire at a people's home in the small hours, by `chance` a night (wake 1475): each hour for
/// `hours` its buildings lose `harm` (a third if sturdy) and its store a `share` of each of `burns`,
/// until `hands` hours of dousing put it out; each other people that helps stands `warmth` warmer.
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
#[serde(default)]
pub struct Fire {
    pub chance: f64,
    pub hours: u64,
    pub harm: f32,
    pub share: f32,
    pub hands: u32,
    pub burns: Vec<String>,
    pub warmth: i32,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct Storm {
    pub name: String,
    pub chance: f64,
}

impl WorldDef {
    /// What a place the world file does not hold (a player's region) yields of an item: a
    /// people's home's yield first. The first place by name was the abbey, so every region's
    /// spring gave 8 water a day; six of the Marevanti League drank from one, and Velori died
    /// of thirst at the Ember Caldera (session 1430, chat note 242.2).
    pub fn region_yield(&self, item: &str) -> Option<&ResourceDef> {
        let homes = self.factions.values().filter_map(|f| self.places.get(&f.home));
        homes.chain(self.places.values()).flat_map(|p| &p.resources).find(|r| r.item == item)
    }
}

/// Winter, the last quarter of the year: sources worked by these skills grow by `growth`
/// a day of what they grow otherwise (drawn water never slows).
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct Winter {
    #[serde(default)]
    pub growth: f32,
    #[serde(default)]
    pub skills: Vec<String>,
}

/// The items of content, and the grandmasters' works made in a world: a work is held in bags as
/// "<item>@<n>" and looked up here like any item, its own name and powers made from its kind's
/// (the user, Nov 15 2026: a grandmaster's (skill 100) work bears its maker's name, is better, and
/// now and then rolls exceptional or legendary, with a glow on the site).
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Items(BTreeMap<String, ItemDef>);

/// A work as the world keeps it (World.works): its kind, its maker's name and its tier, or for a
/// rolled item (rarity 1 magic, 2 rare, 3 unique) its name and the powers its affixes give.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Work {
    pub item: String,
    pub maker: String,
    /// 1 masterwork, 2 exceptional, 3 legendary.
    pub tier: u8,
    #[serde(default)]
    pub tick: u64,
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub rarity: u8,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Its affixes' powers by stat, summed (content/affixes.json `stat`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub mods: BTreeMap<String, i32>,
    /// Made by a grandmaster: a treasure.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub grand: bool,
    /// The unique (content/uniques.json) it is.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unique: String,
}

/// A prefix or suffix a made item may roll (the user, Nov 16 2026: Diablo-style itemisation).
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct AffixDef {
    /// weapon, armor (armor, shields and wards), ward, tool.
    pub slots: Vec<String>,
    /// prefix or suffix.
    pub fix: String,
    /// Its name at each tier; past the last, the last.
    pub names: Vec<String>,
    /// What it gives: a power items have (power, power_pct, pierce, drains_pct, deft, charm, haggle,
    /// carry, work_pct, wear_pct, bulk, reach) or one only combat reads (Item.mods).
    pub stat: String,
    /// Its most at tiers I-IV (maker's skill 0, 40, 70, 100); 0 where it does not roll.
    pub tiers: Vec<i32>,
    /// Rolls only on a kind that has this power already (a tool's work, armor's bulk).
    #[serde(default)]
    pub needs: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct RareNames {
    pub first: Vec<String>,
    /// By slot (weapon, armor, tool).
    pub second: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct AffixesDef {
    pub affixes: BTreeMap<String, AffixDef>,
    pub rare_names: RareNames,
}

/// A one-of-a-kind item a grandmaster's work may turn out as, once in a world: its kind, powers and
/// gift (a power no roll gives, by a generic name combat knows).
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct UniqueDef {
    pub base: String,
    pub name: String,
    #[serde(default)]
    pub mods: BTreeMap<String, i32>,
    #[serde(default)]
    pub gift: String,
    #[serde(default)]
    pub about: String,
}

/// The affix slot an item's kind rolls from.
pub fn slot(d: &ItemDef) -> Option<&'static str> {
    match d.kind.as_str() {
        "weapon" => Some("weapon"),
        "armor" | "shield" | "ward" => Some("armor"),
        "tool" => Some("tool"),
        _ => None,
    }
}

/// Whether an item of this kind has the power an affix needs.
pub fn has_power(d: &ItemDef, stat: &str) -> bool {
    match stat {
        "" => true,
        "power" => d.power > 0,
        "work" => d.work > 0.0,
        "wear" => d.wear > 0.0,
        "bulk" => d.bulk > 0,
        _ => false,
    }
}

/// A rolled piece's powers in a few words, for the night: "+45% strength, fire 1-14, 10% second blow".
pub fn mods_text(content: &Content, w: &Work) -> String {
    w.mods.iter().map(|(k, v)| match k.as_str() {
        "power_pct" => format!("+{v}% strength"),
        "power" => format!("+{v} strength"),
        "dmg" => format!("+{v} harm"),
        "hit" => format!("+{v} to hit"),
        "fire" | "cold" | "lightning" => format!("{k} 1-{v}"),
        "holy" => format!("holy 1-{v} on the dead"),
        "poison" | "bleed" => format!("{k} 1-{v} for 3 rounds"),
        "drains_pct" => format!("drinks {v}% of harm"),
        "crit" => format!("telling blow {v} sooner"),
        "crit_pct" => format!("+{v}% telling harm"),
        "double" => format!("{v}% a second blow"),
        "reach" => "reach".into(),
        "deft" => format!("+{v} stealing"),
        "wear_pct" => format!("wears {v}% less"),
        "work_pct" => format!("works {v}% faster"),
        "bulk" => format!("{v} lighter"),
        "regen" => format!("heals {v} a round"),
        "heal_h" => format!("heals {v} an hour"),
        "deflect" => format!("-{v} harm a blow"),
        "evade" => format!("dodges {v}%"),
        k if k.starts_with("resist_") => format!("resists {} {v}%", &k[7..]),
        k if k.starts_with("slay_") => format!("+{v}% on {}", match &k[5..] { "man" => "people", "undead" => "the dead", _ => "beasts" }),
        k if k.starts_with("gift_") => content.uniques.get(&w.unique).map_or(k[5..].replace('_', " "), |u| u.about.clone()),
        _ => format!("+{v} {k}"),
    }).collect::<Vec<_>>().join(", ")
}

pub const TIERS: [&str; 4] = ["", "masterwork", "exceptional", "legendary"];

/// The works known to this process: told by the world when it loads or one is made; each looked up
/// is made once from its kind and kept for the process's life (there are few).
static WORKS: std::sync::Mutex<BTreeMap<String, Work>> = std::sync::Mutex::new(BTreeMap::new());
static MADE: std::sync::Mutex<BTreeMap<String, &'static (String, ItemDef)>> = std::sync::Mutex::new(BTreeMap::new());

pub fn know_works(works: &BTreeMap<String, Work>) {
    let mut w = WORKS.lock().unwrap();
    for (k, v) in works {
        if w.get(k) != Some(v) {
            MADE.lock().unwrap().remove(k);
            w.insert(k.clone(), v.clone());
        }
    }
}

/// The ids of the works known, for finding one by its name.
pub fn work_ids() -> Vec<String> {
    WORKS.lock().unwrap().keys().cloned().collect()
}

/// A work's powers from its kind's: a masterwork a third better and twice as hard-wearing, an
/// exceptional one 60% and a treasure, a legendary one twice and never breaking.
pub fn work_def(base: &ItemDef, w: &Work) -> ItemDef {
    if w.rarity > 0 {
        return rolled_def(base, w);
    }
    let mut d = base.clone();
    let t = w.tier.clamp(1, 3) as usize;
    let (more, value, wear) = [(0.0, 1, 1.0), (0.3, 3, 0.5), (0.6, 6, 0.25), (1.0, 15, 0.0)][t];
    d.name = format!("{}'s {} {}", w.maker, TIERS[t], base.name);
    d.value = base.value.max(5) * value;
    if base.power > 0 {
        d.power = base.power + ((base.power as f32 * more).round() as i32).max(1);
    }
    if base.parry > 0 {
        d.parry = base.parry + ((base.parry as f32 * more).round() as i32).max(1);
    }
    d.work = base.work * (1.0 + more);
    d.mends = base.mends * (1.0 + more);
    d.tames = base.tames * (1.0 + more);
    d.carry = base.carry + (base.carry as f32 * more) as u32;
    d.wear = base.wear * wear;
    d.treasure = base.treasure || t >= 2;
    d.glow = t as u8;
    d
}

/// A rolled item's powers: its kind's with its affixes' (or its unique's) added; what no field
/// holds yet goes to `mods` for combat.
pub fn rolled_def(base: &ItemDef, w: &Work) -> ItemDef {
    let mut d = base.clone();
    d.name = w.name.clone();
    let pct = |x: f32, p: i32| x * (1.0 + p as f32 / 100.0);
    for (stat, &v) in &w.mods {
        match stat.as_str() {
            "power_pct" => d.power = base.power + ((base.power * v) as f32 / 100.0).round().max(1.0) as i32,
            "power" => d.power += v,
            "pierce" => d.pierce += v,
            "drains_pct" => d.drains += v as f32 / 100.0,
            "deft" => d.deft += v as u32,
            "charm" => d.charm += v,
            "haggle" => d.haggle += v as u32,
            "carry" => d.carry += v as u32,
            "work_pct" => d.work = pct(base.work, v),
            "wear_pct" => d.wear = base.wear * (1.0 - v.min(100) as f32 / 100.0),
            "bulk" => d.bulk = base.bulk.saturating_sub(v as u32),
            "reach" => d.reach = true,
            _ => {
                d.mods.insert(stat.clone(), v);
            }
        }
    }
    let worth = w.mods.len() as u32 + [0, 1, 3, 15][w.rarity.min(3) as usize];
    d.value = base.value.max(5) * (1 + worth);
    d.treasure = base.treasure || w.rarity == 3 || w.grand;
    d.glow = w.rarity.min(3);
    d
}

impl Items {
    fn work(&self, k: &str) -> Option<&'static (String, ItemDef)> {
        let (base, _) = k.split_once('@')?;
        if let Some(d) = MADE.lock().unwrap().get(k) {
            return Some(d);
        }
        let w = WORKS.lock().unwrap().get(k)?.clone();
        let d: &'static (String, ItemDef) = Box::leak(Box::new((k.to_string(), work_def(self.0.get(base)?, &w))));
        MADE.lock().unwrap().insert(k.to_string(), d);
        Some(d)
    }
    pub fn get<Q: AsRef<str> + ?Sized>(&self, k: &Q) -> Option<&ItemDef> {
        let k = k.as_ref();
        self.0.get(k).or_else(|| self.work(k).map(|d| &d.1))
    }
    pub fn get_key_value<Q: AsRef<str> + ?Sized>(&self, k: &Q) -> Option<(&String, &ItemDef)> {
        let k = k.as_ref();
        self.0.get_key_value(k).or_else(|| self.work(k).map(|d| (&d.0, &d.1)))
    }
    pub fn contains_key<Q: AsRef<str> + ?Sized>(&self, k: &Q) -> bool {
        self.get(k).is_some()
    }
}

impl std::ops::Deref for Items {
    type Target = BTreeMap<String, ItemDef>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for Items {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<Q: AsRef<str> + ?Sized> std::ops::Index<&Q> for Items {
    type Output = ItemDef;
    fn index(&self, k: &Q) -> &ItemDef {
        self.get(k).unwrap_or_else(|| panic!("no item {}", k.as_ref()))
    }
}

fn is_zero_u8(x: &u8) -> bool {
    *x == 0
}

/// Static rules shared by every world: items, recipes, buildings.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Content {
    pub items: Items,
    pub recipes: BTreeMap<String, RecipeDef>,
    pub buildings: BTreeMap<String, BuildingDef>,
    /// Wild beasts and foes that roam outside the settlements.
    pub wild: BTreeMap<String, WildDef>,
    pub caravan: CaravanDef,
    #[serde(default)]
    pub loot: LootDef,
    /// A people's creed by faction id, told to each of its members.
    pub creeds: BTreeMap<String, CreedDef>,
    /// What a faith founded in play has grown into, by its name: more gifts its sermons give.
    #[serde(default)]
    pub faiths: BTreeMap<String, FaithDef>,
    pub beliefs: BTreeMap<String, BeliefDef>,
    /// A people's sign (an emoji) by faction id; founders may pick their own.
    pub sigils: BTreeMap<String, String>,
    /// Trades one takes up two of: their skills grow in full, any other only a little.
    pub professions: BTreeMap<String, ProfessionDef>,
    /// What a life is called by the skill held highest ("smithing": "the Smith"); skills not named give none.
    pub titles: BTreeMap<String, String>,
    /// Weaknesses some characters carry: the engine holds them to it.
    pub flaws: BTreeMap<String, FlawDef>,
    /// How one takes a bidding: each character's night picks one once, a player may change it.
    #[serde(default)]
    pub natures: BTreeMap<String, NatureDef>,
    pub spells: BTreeMap<String, SpellDef>,
    /// Strengths some characters earn: the engine holds them to them too.
    pub virtues: BTreeMap<String, VirtueDef>,
    pub fever: FeverDef,
    pub explore: ExploreDef,
    /// Goods taken out of the game, each to the kept kind it becomes in any world that holds it.
    #[serde(default)]
    pub retired: BTreeMap<String, String>,
    /// Day prompt variants, those on trial played by a random share of the folk (view::variant).
    #[serde(default)]
    pub variants: Vec<VariantDef>,
    /// What a people may grow into by building (war, the forge, trade, shadows...): buildings and
    /// recipes of a path open at a rank, and work at its skills goes faster at home as it rises.
    #[serde(default)]
    pub paths: BTreeMap<String, PathDef>,
    /// What one may feel, raised by what befalls one (mood.rs): each kind's words and fixed effects.
    #[serde(default)]
    pub moods: BTreeMap<String, MoodDef>,
    /// Prefixes and suffixes made gear may roll, and names for rares.
    #[serde(default)]
    pub affixes: AffixesDef,
    #[serde(default)]
    pub uniques: BTreeMap<String, UniqueDef>,
}

/// A feeling one may be ruled by. Effects bound to a target (might, raid) hold against it, its
/// people or its folk; with no target, against all.
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct MoodDef {
    /// Said before the target: "furious with".
    pub felt: String,
    /// Said with no target: "furious".
    pub alone: String,
    /// What it does to one, told with it.
    #[serde(default)]
    pub effect: String,
    /// What it does when it has no one to point at (an unseen thief), if not `effect`.
    #[serde(default)]
    pub effect_alone: String,
    /// Added to hit and harm in a fight.
    #[serde(default)]
    pub might: i32,
    /// Added to one's strength when raiding.
    #[serde(default)]
    pub raid: i32,
    /// Added to one's chance of getting away when running from a fight.
    #[serde(default)]
    pub flee: f64,
    /// Work pace times this (0: unchanged).
    #[serde(default)]
    pub work: f32,
    /// Added to one's charisma when persuading.
    #[serde(default)]
    pub charm: i32,
    /// Passed in talk to one who trusts the speaker, weaker.
    #[serde(default)]
    pub spreads: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PathDef {
    pub name: String,
    pub icon: String,
    /// The skills it serves: its recipes are those made with them.
    pub skills: Vec<String>,
    /// The path's own hall, which rises without end.
    pub hall: String,
}

/// A change to the day prompt, tried on some of the folk beside the plain one: the world tests
/// several at once and Logos keeps what plays better (the user, Nov 8 2026).
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct VariantDef {
    pub id: String,
    /// What it tries, and why.
    #[serde(default)]
    pub note: String,
    /// Sections left out, by how their heading begins ("YOU REMEMBER" for "== YOU REMEMBER ==").
    #[serde(default)]
    pub drop: Vec<String>,
    /// Lines left out, by how they begin.
    #[serde(default)]
    pub cut: Vec<String>,
    /// Text replaced: [from, to].
    #[serde(default)]
    pub replace: Vec<(String, String)>,
    /// A line set just above the options (at night, at the end).
    #[serde(default)]
    pub add: String,
    /// Words added to the day's system text.
    #[serde(default)]
    pub system: String,
    /// New view code on trial: the features src/view.rs shows only to this arm (view::trying),
    /// what the prompt might tell that nobody thought of (the user, Nov 17 2026).
    #[serde(default)]
    pub show: Vec<String>,
    /// A variant of the night's prompt, judged by the day after it, not of the day's.
    #[serde(default)]
    pub night: bool,
    /// The session it began in.
    #[serde(default)]
    pub born: u64,
    /// Its verdict once its trial ended ("won: ...", "lost: ..."), with its numbers; an ended one
    /// stays in the file, so the file is the family tree of what was tried.
    #[serde(default)]
    pub ended: String,
}

/// A spell: cast at someone anywhere in the valley (read, plant, forget), or in a fight (terror,
/// drain), by one with the skill, burning its reagents from the pack (at home also the store).
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SpellDef {
    pub name: String,
    /// "read" (their secret, plan, goals and thoughts), "plant" (a thought they take for their own),
    /// "forget" (someone falls out of their mind), "terror" (a foe in the fight flees),
    /// "drain" (harm a foe in the fight and heal oneself by it).
    pub effect: String,
    #[serde(default = "necromancy")]
    pub skill: String,
    #[serde(default)]
    pub min_skill: u32,
    pub reagents: Bag,
    /// A drain's harm: 1 to this, plus half one's skill.
    #[serde(default)]
    pub power: u32,
    #[serde(default)]
    pub note: String,
}

impl SpellDef {
    pub fn in_fight(&self) -> bool {
        matches!(self.effect.as_str(), "terror" | "drain")
    }
}

fn necromancy() -> String {
    "necromancy".into()
}

/// How a character takes a bidding (`natures.json`).
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct NatureDef {
    pub name: String,
    /// What its bearer is told beside a whisper, blunt: a night that wrote its own softened it
    /// ("loyal to your own" for a murderous thief) and the deeds stayed the same (Nov 8 2026).
    pub line: String,
}

/// A weakness the engine enforces, so a model cannot reason it away.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FlawDef {
    /// What it is called ("drunkenness").
    pub name: String,
    /// What it does, in a line for the viewer's card.
    #[serde(default)]
    pub effect: String,
    /// What its bearer is told about it.
    pub text: String,
    /// What gives it to one who has none: "habit" (what it craves, often taken), "murder"
    /// (killing one who is no enemy), "beaten" (beaten senseless) or "robbed" (of a purse).
    #[serde(default)]
    pub gained_by: String,
    /// Told when it takes hold, after the bearer's name.
    #[serde(default)]
    pub onset: String,
    /// What it hungers for: items drunk at once when carried, or "coins" (a growing purse).
    /// A day without it shakes the hands.
    #[serde(default)]
    pub craves: Vec<String>,
    /// Hours a craved drink keeps one drunk.
    #[serde(default)]
    pub drunk_hours: u32,
    /// Drunk, one's words slur.
    #[serde(default)]
    pub slur: bool,
    /// Drunk, one blurts one's secret to the next one talked to.
    #[serde(default)]
    pub blurts: bool,
    /// Drunk, one sees someone here as a risen corpse in a living face.
    #[serde(default)]
    pub visions: bool,
    /// Added to one's charisma in a persuasion roll (greed's grasping manner, halved once weakened).
    /// It once kept the hand shut for gifts: Malachias never handed Raivo the axe he had paid for (Day 2616).
    #[serde(default)]
    pub charm: i32,
    /// Sleep rests one half as well.
    #[serde(default)]
    pub restless: bool,
    /// One's hands are slow in a fight.
    #[serde(default)]
    pub craven: bool,
    /// The chance that what breeds it gives it (1 if unset): nearly all the living carried a flaw.
    #[serde(default)]
    pub chance: f64,
    /// How hard one works and fights while the craving shakes one's hands (0.6 if unset).
    #[serde(default)]
    pub shake: f32,
}

/// A strength earned by mastering a flaw or by deeds, kept only by living it.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct VirtueDef {
    pub name: String,
    /// What it does, in a line for the viewer's card.
    #[serde(default)]
    pub effect: String,
    /// What its bearer is told about it.
    pub text: String,
    /// Told when it is found, after the bearer's name.
    pub onset: String,
    /// The flaw (by name) whose mastery grows it, or "word" (debts repaid and orders delivered in a row).
    pub grows_from: String,
    /// The deed that keeps it ("fight", "give", "spare", "keep_word").
    #[serde(default)]
    pub lived_by: String,
    /// What the fading are told to do, in a few words ("fight").
    #[serde(default)]
    pub keep: String,
    /// Days without its deed before it fades, and as many more before it is gone; 0 never.
    #[serde(default)]
    pub fade_days: u32,
    /// What ends it at once: "drink" (drinking deep again), "murder", "break_word" (a broken debt).
    #[serde(default)]
    pub lost_by: String,
    /// Drugs and poison slipped into one's food are tasted and set aside.
    #[serde(default)]
    pub clear_head: bool,
    /// A gift wins the one given to (+1 trust).
    #[serde(default)]
    pub generous: bool,
    /// A fallen foe one spares is won (+2 trust).
    #[serde(default)]
    pub merciful: bool,
    /// Added to one's hit in a fight.
    #[serde(default)]
    pub hit: i32,
    /// Others are told one keeps one's word.
    #[serde(default)]
    pub trusted: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ProfessionDef {
    pub text: String,
    pub skills: Vec<String>,
    /// Deeds only this trade may do (a builder lays foundations); deeds no trade names are anyone's.
    #[serde(default)]
    pub verbs: Vec<String>,
    /// Its skills harden the body: one's best level in them is one's might, which carries heavy armor.
    #[serde(default)]
    pub hardy: bool,
    /// Only these peoples may take it up; none named, anyone.
    #[serde(default)]
    pub factions: Vec<String>,
    /// How the weapons of each of its skills strike (a blade sure, an axe wild).
    #[serde(default)]
    pub styles: BTreeMap<String, Style>,
}

/// How a weapon skill strikes: added to the roll to hit, how far below 20 a roll is a telling
/// blow (it lands and doubles the dice), and how many dice the same harm is dealt in (1 wild, 3 steady).
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Style {
    #[serde(default)]
    pub aim: i32,
    #[serde(default)]
    pub crit: u32,
    #[serde(default)]
    pub dice: u32,
}

impl Content {
    pub fn style(&self, skill: &str) -> Style {
        self.professions.values().find_map(|p| p.styles.get(skill)).cloned().unwrap_or_default()
    }
}

impl ProfessionDef {
    pub fn open_to(&self, faction: &str) -> bool {
        self.factions.is_empty() || self.factions.iter().any(|f| f == faction)
    }
}

/// What exploring finds once a place's hidden roads are known. A place holds
/// a few finds by its kind, and each is spent for good: a shorter road (one a
/// place), a vein that does not grow back, or a cache left on the ground.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ExploreDef {
    /// Finds a place of this kind holds; kinds not named hold none.
    pub finds: BTreeMap<String, u32>,
    /// A found road must cut the way between its ends to this share or less.
    pub shortcut: f32,
    pub veins: Vec<VeinDef>,
    pub caches: Vec<CacheDef>,
    /// One of a kind: found once in the whole world, told of where it may lie.
    #[serde(default)]
    pub relics: Vec<RelicDef>,
    /// The sea beyond a harbour, explored from a ship one can sail.
    #[serde(default)]
    pub sea: SeaDef,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct SeaDef {
    /// Finds the sea beyond each harbour holds.
    pub finds: u32,
    /// Islands, each found once in the world: a new place a sea lane from the harbour it was found from.
    pub isles: Vec<IsleDef>,
    /// Wrecks, found like a cache.
    pub wrecks: Vec<CacheDef>,
    /// Every this many days storms give back one spent find beyond each harbour (0: never).
    #[serde(default)]
    pub renew_days: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct IsleDef {
    pub name: String,
    pub kind: String,
    pub description: String,
    pub plots: u32,
    pub resources: Vec<ResourceDef>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RelicDef {
    pub item: String,
    pub kinds: Vec<String>,
    pub tale: String,
    #[serde(default)]
    pub min_skill: u32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct VeinDef {
    pub item: String,
    pub stock: f32,
    pub hours_per_unit: f32,
    pub skill: String,
    pub source: String,
    pub kinds: Vec<String>,
    #[serde(default)]
    pub min_skill: u32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CacheDef {
    pub bag: Bag,
    pub text: String,
    #[serde(default)]
    pub min_skill: u32,
}

/// A belief a faith's founding people's player may pick for a slot its faith works opened (Ossi,
/// Nov 30 2026: a Civ-like tree; founder beliefs for the people, follower ones for the believers).
/// Its effect is the engine's, by its id.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct BeliefDef {
    pub slot: String,
    pub name: String,
    pub text: String,
}

/// A faith founded in play, as it has grown: Logos adds gifts by where its canon and legends lead.
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct FaithDef {
    /// Boon kinds its sermons give besides the one chosen at its founding.
    #[serde(default)]
    pub gifts: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CreedDef {
    pub text: String,
    /// The creed in short, for the day view; the night has it in full.
    #[serde(default)]
    pub day: String,
    /// Its members never steal from each other or their own store: not offered, not allowed.
    #[serde(default)]
    pub no_theft_within: bool,
    /// Its members know where each other are and what they are doing, to plan jobs together.
    #[serde(default)]
    pub kin_known: bool,
    /// Its members' unseen thefts leave its mark: the robbed and the valley learn which people
    /// did it, never which of them (a player asked the Brotherhood be feared, session 233).
    #[serde(default)]
    pub calling_card: bool,
    /// What a member has is the people's: no home or stash of one's own (the Brotherhood's den).
    #[serde(default)]
    pub shared_goods: bool,
    /// Its treasury pays the altar for a fallen member at the next midnight, as each swore on
    /// joining (the Brotherhood's own proposal, session 482).
    #[serde(default)]
    pub raise_own: bool,
}

/// A sickness caught at night, likelier where the sick sleep. Tending with
/// any healing item breaks it by a chance the skill raises.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FeverDef {
    pub hours: u64,
    /// Health lost each hour while it lasts; rest and sleep do not heal the sick.
    pub harm: f32,
    pub skill: String,
    /// Chance a dawn that a sickness breaks out by itself at one peopled home: nobody fell ill by
    /// chance, and the Marevanti League asked for plagues that healers and infirmaries answer (session 1520).
    #[serde(default)]
    pub outbreak: f64,
    /// Chance an hour that someone awake beside the fevered catches it, where no infirmary keeps the sick apart.
    #[serde(default)]
    pub spread: f64,
}

/// Traders from beyond the valley who come and go on a fixed round.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CaravanDef {
    /// The places it visits in turn, one a visit.
    pub route: Vec<String>,
    /// It first arrives on this day (as the clock counts) and every `every_days` after.
    pub day: u64,
    pub every_days: u64,
    pub arrive_hour: u64,
    pub stays_hours: u64,
    /// Coins it first comes with. It keeps its purse from visit to visit, and what it buys
    /// it carries on to sell at its next stops; a spent purse buys nothing (the user, Oct 29 2026).
    pub purse: u32,
    /// Its price for an item halves for each this many of it in its wagons.
    pub depth: f32,
    /// Materials it buys at their full worth up to this many in its wagons, then halves for each
    /// this many more: 2 coins a plank, halving every 15, carried 30 off while the Brotherhood
    /// wanted 600 and the Pact kept 1,028 (the user, Oct 30 2026).
    #[serde(default)]
    pub bulk: f32,
    /// What it brings from beyond the valley: each visit tops its wagons up to this.
    pub sells: Bag,
    /// While it is in the valley, its boats also put in here, selling `port_sells`
    /// (a player's proposal, session 624: a sea port at Smugglers' Stair).
    #[serde(default)]
    pub port: String,
    #[serde(default)]
    pub port_sells: Bag,
    /// Whether the boats also buy from its purse; wary of a thieves' landing, they did not
    /// (the Brotherhood's proposal, session 667: their goods go to folk who come to the Stair).
    #[serde(default)]
    pub port_buys: bool,
    /// Sailors ashore at the port while the boats are in and unrobbed: a crowd for shows and dice
    /// with coin from overseas (chat note 61.1: shows at the Stair drew 1-4, mostly brothers).
    #[serde(default)]
    pub crew: u32,
    /// The coins each sailor brings ashore a visit to spend on shows and dice; once spent they pay
    /// no more: tips from overseas with no bound made the Brotherhood 785,000 coins (the user, Nov 3 2026).
    #[serde(default)]
    pub shore_pay: u32,
    /// A black market at the port, open at all hours: rare goods at wild prices, a risky deal
    /// (the Brotherhood's proposal, session 631).
    #[serde(default)]
    pub black: BlackMarketDef,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct BlackMarketDef {
    /// What it sells, any day, up to `most` of each a deal.
    pub wares: Vec<String>,
    pub most: u32,
    /// Its price is an item's value times this, rolled anew for each ware each day.
    pub markup: (u32, u32),
    /// Chances a deal is short-changed (half the goods) or ends at knifepoint (no goods, `harm`).
    pub short: f32,
    pub knife: f32,
    pub harm: f32,
}

impl BlackMarketDef {
    /// What one `item` costs on `day`.
    pub fn asks(&self, content: &Content, item: &str, day: u64) -> u32 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (item, day).hash(&mut h);
        let (lo, hi) = self.markup;
        content.items[item].value.max(1) * (lo + (h.finish() % (hi - lo + 1) as u64) as u32)
    }
}

impl CaravanDef {
    /// Hours since its latest visit began.
    pub fn since(&self, tick: u64) -> u64 {
        let period = 24 * self.every_days;
        (tick + period - (24 * (self.day - 1) + self.arrive_hour) % period) % period
    }

    /// Hours into this visit, while it is here.
    pub fn stay(&self, tick: u64) -> Option<u64> {
        Some(self.since(tick)).filter(|h| *h < self.stays_hours)
    }

    /// The tick it next arrives.
    pub fn next(&self, tick: u64) -> u64 {
        tick + 24 * self.every_days - self.since(tick)
    }

    /// Where the visit under way (or the last one) is: the route's places in turn.
    pub fn place_at(&self, tick: u64) -> &str {
        let first = 24 * (self.day - 1) + self.arrive_hour;
        let visit = tick.saturating_sub(first) / (24 * self.every_days);
        // No route: the wagons no longer come (regions: each people trades by its own), the boats still do.
        if self.route.is_empty() {
            return "";
        }
        &self.route[visit as usize % self.route.len()]
    }

    /// Where it is now, or where it comes next.
    pub fn place_now(&self, tick: u64) -> &str {
        if self.stay(tick).is_some() { self.place_at(tick) } else { self.place_at(self.next(tick)) }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WildDef {
    pub name: String,
    pub strength: i32,
    /// Powers its blows and hide have, as rolled gear's (combat::Fighter.mods): an ember drake's
    /// fire, a barrow wight's cold, a wyrm's resists. What makes a resist worth wearing.
    #[serde(default)]
    pub mods: BTreeMap<String, i32>,
    /// Attacks people nearby; otherwise shy game.
    #[serde(default)]
    pub aggressive: bool,
    /// An animal or vermin, turned by ratsbane and ratting dogs.
    #[serde(default)]
    pub beast: bool,
    /// A troll, turned by cold iron.
    #[serde(default)]
    pub troll: bool,
    /// Game: whoever takes the kill dresses a tenth more of its loot per hunting level.
    #[serde(default)]
    pub game: bool,
    /// A raiding band: comes three together, roams anywhere and falls on
    /// settlements it reaches. Other creatures keep to their country.
    #[serde(default)]
    pub roams: bool,
    /// Breaking in, it carries off the most valuable goods, not only food,
    /// and keeps them until someone kills it.
    #[serde(default)]
    pub plunders: bool,
    /// At a settlement it batters its strongest wall down a level before the
    /// fight, and beaten back it lumbers off alive to come again.
    #[serde(default)]
    pub breaches: bool,
    /// At a settlement it flies over the walls and carries off a share of the
    /// richest store before the fight; beaten back, it flies off to come again.
    #[serde(default)]
    pub hoards: bool,
    /// An item it hunts: it follows whoever carries it, road by road, and
    /// beating them takes it back, to keep until someone kills it.
    #[serde(default)]
    pub seeks: Option<String>,
    /// Its grave: holding what it seeks, or with nobody carrying it, it walks
    /// back there and lies on it until someone kills it. A hoarder goes there only once gorged.
    #[serde(default)]
    pub rests: Option<String>,
    /// A lord of the wild: it lies at its grave from the first, keeping the relic it seeks, and
    /// comes once in a world, so a band must kill it for the relic (the user, Oct 29 2026).
    #[serde(default)]
    pub keeps: bool,
    /// Renown to every people with a hand in its kill, kept for good (the user, Oct 30 2026: a
    /// boss slain should bring fame to all who fought it).
    #[serde(default)]
    pub glory: u32,
    /// A hunter from outside after the highest price on a head (creatures::most_wanted): it
    /// follows the mark, strikes only away from their people's home, and beating them takes
    /// head and bounty out of the valley.
    #[serde(default)]
    pub bounty: bool,
    /// Chance a dawn that its breath carries a fever over one people's home, all of that people
    /// there falling ill unless a ward holds it off, for as long as it lives.
    #[serde(default)]
    pub sickens: f64,
    /// Coins its fever takes from the people's treasury for each one it lays low (at most a
    /// twentieth of it each), carried to its lair for whoever kills it.
    #[serde(default)]
    pub tithe: u32,
    /// Chance a dawn that its dead climb out of one people's wells and drag the costliest thing in
    /// their store down to its lair, for whoever kills it, unless the dead are laid there.
    #[serde(default)]
    pub drags: f64,
    /// Chance a dawn that it flies over the home of the people with the fattest treasury and
    /// carries a fortieth of it (at most COVET_MAX) to its lair, for whoever kills it or lifts it.
    #[serde(default)]
    pub covets: f64,
    /// It eats carrion: a carrion reek within its reach draws it.
    #[serde(default)]
    pub carrion: bool,
    /// One of the dead (or another kind): it does not fall on people of its kind.
    #[serde(default)]
    pub species: String,
    /// Place kinds it lives in.
    pub haunts: Vec<String>,
    /// Won over with bait by one with the husbandry for it, it becomes this kind of minion.
    #[serde(default)]
    pub tame: Option<TameDef>,
    /// What the one who kills it takes (coins too).
    pub loot: Bag,
    /// Gear it may carry: each item one in a hundred times its number, rolled at the kill.
    #[serde(default)]
    pub drops: Bag,
    /// Kinds of goods (drink, food) a band of it breaking in carries off first, by the dozen.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub craves: Vec<String>,
    /// Coins each of a plundering band carries off from the treasury it breaks into (at most a tenth of it).
    #[serde(default)]
    pub pillage: u32,
}

/// Rare finds and happenings (loot.json): caches a treasure map opens, raiders who come
/// from outside now and then, and merchant fleets paying wild prices for a few days.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct LootDef {
    #[serde(default)]
    pub caches: BTreeMap<String, TreasureDef>,
    #[serde(default)]
    pub raids: Vec<RaidDef>,
    #[serde(default)]
    pub fleets: Vec<FleetDef>,
    #[serde(default)]
    pub tourneys: Vec<TourneyDef>,
    #[serde(default)]
    pub fallen: Vec<FallenDef>,
}

fn far_wounded() -> String {
    "the far lord's wounded".into()
}

/// The wounded of a far skirmish or a wreck (loot.rs): left at a place for `days`, paid for at an infirmary.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FallenDef {
    pub id: String,
    /// Chance a dawn, while none lie unborne.
    pub chance: f64,
    pub men: (u32, u32),
    /// Coins each pays, tended at an infirmary, and the item he gives besides.
    pub pay: (u32, u32),
    pub gives: String,
    pub days: u64,
    /// Who they are, in the lines and rescue news ("the far lord's wounded").
    #[serde(default = "far_wounded")]
    pub called: String,
    /// Place kinds they may lie at (empty: any).
    #[serde(default)]
    pub kinds: Vec<String>,
    /// A wild kind and how many of it hold the field over them: none is lifted while one stands.
    #[serde(default)]
    pub foes: Option<(String, (u32, u32))>,
    /// Told at dawn: {n}, {place}, {when}, {pay}, {gives}, {foes}; when the last unborne die: {place}.
    pub news: String,
    pub gone: String,
}

/// A far lord's tourney (loot.rs): proclaimed at dawn two days ahead, fought at noon.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TourneyDef {
    pub id: String,
    /// Chance a dawn, while none is proclaimed.
    pub chance: f64,
    pub purse: (u32, u32),
    /// The champion's prize, an item (with renown).
    pub prize: String,
    /// Told to the valley at dawn: {place}, {when}, {purse}, {prize}, {skill}.
    pub news: String,
    /// A contest of one of these skills, picked when proclaimed, instead of arms: those of its
    /// level `floor` or more enter, the better hand most often winning.
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub floor: u32,
    /// What it is called in the folk's lines ("a far guild's masters' fair").
    #[serde(default)]
    pub called: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TreasureDef {
    pub name: String,
    /// Place kinds it may lie in (any place out of the homes if none of them is near).
    pub kinds: Vec<String>,
    /// Wild kinds that guard it, `count` of them drawn from these.
    pub guards: Vec<String>,
    pub count: (u32, u32),
    pub coins: (u32, u32),
    /// Goods always in it, so many of each between the two.
    #[serde(default)]
    pub goods: BTreeMap<String, (u32, u32)>,
    /// Goods that may be in it, one each, the chance in a hundred: another map leads on.
    #[serde(default)]
    pub rolls: Bag,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RaidDef {
    pub id: String,
    /// Wild kind that comes, `count` of them.
    pub kind: String,
    pub count: (u32, u32),
    /// Chance a dawn.
    pub chance: f64,
    /// Only a home on a sea lane.
    #[serde(default)]
    pub coast: bool,
    /// Only the home of the people with the fattest treasury, and only once it holds `richest_floor`.
    #[serde(default)]
    pub richest: bool,
    #[serde(default)]
    pub richest_floor: u32,
    /// Only the home of the people owing most in refused claims (grievances); on leaving, the coin
    /// it took goes alike to the peoples holding them.
    #[serde(default)]
    pub wanted: bool,
    /// It lies in wait on the roads for that people's wagons where they call, never at a home's walls:
    /// thirteen Free Companies in 20 sessions fell on Spice Isle and Isola and were slain at once (session 1758).
    #[serde(default)]
    pub roads: bool,
    /// Days before those left go back where they came from, with what they carry.
    pub stays_days: u64,
    /// Told to the valley at dawn: {n}, {name}, {home}, {days}.
    pub news: String,
    pub gone: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FleetDef {
    pub id: String,
    pub chance: f64,
    pub stays_days: u64,
    /// Goods it may want: it picks `pick` of them each visit.
    pub wants: Vec<String>,
    pub pick: usize,
    /// So many of each it buys, between the two.
    pub most: (u32, u32),
    /// Its price, so many times an item's worth, between the two.
    pub times: (u32, u32),
    /// Sailors who come ashore while it lies in, and the coins each brings to spend.
    #[serde(default)]
    pub crew: (u32, u32),
    #[serde(default)]
    pub shore_pay: u32,
    /// What it is called in the view and the log ("merchant fleet" when empty).
    #[serde(default)]
    pub name: String,
    /// It runs in at a cove on the sea lanes, no people's home, so no harbour's dues.
    #[serde(default)]
    pub cove: bool,
    /// Buildings it sails for: it puts in at a peopled shore home where one stands, whatever its
    /// berths (every fleet put in at Isola, the most berths, while the Library's harbour lay idle).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seeks: Vec<String>,
    /// It comes by road, not sea: to any open place where one of `seeks` stands, a fair whose
    /// folk come ashore as a fleet's sailors do, and any on patrol there may fall on it, ship or none.
    #[serde(default)]
    pub road: bool,
    /// It asks only for goods someone in the valley holds, one being enough (a fence's named
    /// treasures, each one of its kind).
    #[serde(default)]
    pub held: bool,
    /// A good it pays in instead of coin, its prices so many of it (the herring busses' fish).
    #[serde(default)]
    pub pays: String,
    /// Told to the valley at dawn: {place}, {comes}, {until}, {wants}.
    pub news: String,
    /// What its hold gives a pirate who beats its crew, so many of each between the two, and how
    /// hard each sailor fights (1 when unset).
    #[serde(default)]
    pub hold: std::collections::BTreeMap<String, (u32, u32)>,
    #[serde(default)]
    pub guard: u32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TameDef {
    /// The minion kind it becomes, or the livestock it becomes in its tamer's pack.
    pub into: String,
    /// The husbandry level it is even odds at, less 4.
    pub skill: u32,
    pub bait: Bag,
    /// Other baits it takes as well: meat that keeps for raw meat, which rots a fifth a day.
    #[serde(default)]
    pub or: Vec<Bag>,
}

impl TameDef {
    /// "2 raw meat (or 1 jerky, or 1 salt meat)".
    pub fn bait_text(&self, content: &Content) -> String {
        let or: String = self.or.iter().map(|b| format!(", or {}", content.bag_text(b))).collect();
        if or.is_empty() { content.bag_text(&self.bait) } else { format!("{} ({})", content.bag_text(&self.bait), &or[2..]) }
    }
}

fn read<T: for<'de> Deserialize<'de>>(path: &Path) -> anyhow::Result<T> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| anyhow::anyhow!("reading {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| anyhow::anyhow!("parsing {}: {e}", path.display()))
}

fn one() -> u32 {
    1
}

/// What anyone can carry with no cart.
pub const PACK: u32 = 100;

impl Content {
    pub fn weight(&self, bag: &Bag) -> u32 {
        bag.iter().filter(|(k, _)| *k != crate::state::COINS).map(|(k, v)| v * self.items.get(k).map_or(1, |d| d.weight)).sum()
    }

    /// How much a pack holding `bag` can carry.
    pub fn pack(&self, bag: &Bag) -> u32 {
        PACK + bag.keys().filter_map(|k| self.items.get(k)).map(|d| d.carry).max().unwrap_or(0)
    }

    /// As much of `more` as weighs `room` or less.
    pub fn cut(&self, mut room: u32, more: &Bag) -> Bag {
        let mut out = Bag::new();
        for (k, v) in more {
            let w = if k == crate::state::COINS { 0 } else { self.items.get(k).map_or(1, |d| d.weight) };
            let n = if w == 0 { *v } else { (*v).min(room / w) };
            room -= n * w;
            if n > 0 {
                out.insert(k.clone(), n);
            }
        }
        out
    }

    /// The path whose skills hold this one.
    pub fn path_of(&self, skill: &str) -> Option<&str> {
        self.paths.iter().find(|(_, p)| p.skills.iter().any(|s| s == skill)).map(|(id, _)| id.as_str())
    }

    pub fn room(&self, bag: &Bag) -> u32 {
        self.pack(bag).saturating_sub(self.weight(bag))
    }

    /// What of `more` fits into a pack holding `bag` (coins always do), or why nothing does.
    pub fn fit(&self, bag: &Bag, more: &Bag) -> Result<Bag, String> {
        let out = self.cut(self.room(bag), more);
        if out.is_empty() && !more.is_empty() {
            let (k, _) = more.iter().next().unwrap();
            let w = self.items.get(k).map_or(1, |d| d.weight);
            return Err(format!("one {} weighs {w}; {}", self.item_name(k), self.full(bag)));
        }
        Ok(out)
    }

    /// Why a pack holding `bag` takes nothing more, and what weighs most in it: Grist, at 219
    /// of 220 with 39 stone and 33 iron ore, tried three times to buy a valley steel (session 561).
    pub fn full(&self, bag: &Bag) -> String {
        let mut heavy: Vec<(u32, &String, u32)> = bag.iter().filter(|(k, _)| *k != crate::state::COINS).map(|(k, v)| (v * self.items.get(k).map_or(1, |d| d.weight), k, *v)).collect();
        heavy.sort_by(|a, b| b.0.cmp(&a.0));
        let top: Vec<String> = heavy.iter().take(3).map(|(w, k, n)| format!("{n} {} (weight {w})", self.item_name(k))).collect();
        format!("your pack is full (weight {} of {}); heaviest: {}; store, sell, give, drop or use goods first", self.weight(bag), self.pack(bag), top.join(", "))
    }


    pub fn load(dir: &Path) -> anyhow::Result<Content> {
        let mut content = Content {
            items: read(&dir.join("items.json"))?,
            recipes: read(&dir.join("recipes.json"))?,
            buildings: read(&dir.join("buildings.json"))?,
            wild: read(&dir.join("creatures.json"))?,
            caravan: read(&dir.join("caravan.json"))?,
            loot: read(&dir.join("loot.json"))?,
            fever: read(&dir.join("fever.json"))?,
            explore: read(&dir.join("explore.json"))?,
            creeds: read(&dir.join("creeds.json"))?,
            faiths: read(&dir.join("faiths.json"))?,
            beliefs: read(&dir.join("beliefs.json"))?,
            sigils: read(&dir.join("sigils.json"))?,
            professions: read(&dir.join("professions.json"))?,
            titles: read(&dir.join("titles.json"))?,
            flaws: read(&dir.join("flaws.json"))?,
            natures: read(&dir.join("natures.json"))?,
            spells: read(&dir.join("spells.json"))?,
            virtues: read(&dir.join("virtues.json"))?,
            retired: read(&dir.join("retired.json"))?,
            variants: if dir.join("variants.json").exists() { read(&dir.join("variants.json"))? } else { vec![] },
            paths: if dir.join("paths.json").exists() { read(&dir.join("paths.json"))? } else { BTreeMap::new() },
            moods: if dir.join("moods.json").exists() { read(&dir.join("moods.json"))? } else { BTreeMap::new() },
            affixes: if dir.join("affixes.json").exists() { read(&dir.join("affixes.json"))? } else { AffixesDef::default() },
            uniques: if dir.join("uniques.json").exists() { read(&dir.join("uniques.json"))? } else { BTreeMap::new() },
        };
        // Gear: any field set beyond what plain goods have.
        let plain = ["name", "kind", "value", "weight", "treasure", "spoils", "found", "renown", "stands_for", "teaches", "skills", "note", "drawn"];
        let raw: BTreeMap<String, serde_json::Map<String, serde_json::Value>> = read(&dir.join("items.json"))?;
        for (k, fields) in raw {
            if let Some(d) = content.items.get_mut(&k) {
                d.gear = fields.keys().any(|f| !plain.contains(&f.as_str()));
            }
        }
        content.add_broken();
        content.check()?;
        Ok(content)
    }

    /// A tool, weapon or armour that breaks is left broken ("broken_sword"), to be mended.
    /// Before, it was gone, and the whetstones and ingots piled up in the stores.
    fn add_broken(&mut self) {
        let worn: Vec<String> = self.items.iter().filter(|(id, d)| d.wear > 0.0 && self.maker(id).is_some()).map(|(id, _)| id.clone()).collect();
        for id in worn {
            let d = &self.items[&id];
            let b = serde_json::json!({"name": format!("broken {}", d.name), "kind": "broken", "value": d.value / 4, "weight": d.weight});
            self.items.insert(format!("broken_{id}"), serde_json::from_value(b).unwrap());
        }
    }

    /// How a broken `item` is mended: by the recipe that makes one alone, for a quarter of its inputs.
    /// Gear it is made from is mended in turn, not spent whole: Rufus was asked a whole iron dagger
    /// to mend a grave-rot dagger (session 514), a tilt wagon a whole cart.
    /// Of several recipes, the first that `have` covers: thieves were asked fleece to mend felted
    /// soles 8 times, though hide and linen make them too (session 517).
    pub fn mend(&self, item: &str, have: &Bag) -> Option<(&RecipeDef, Bag)> {
        let ways: Vec<_> = self.recipes.values().filter(|r| Self::makes_one(r, item)).map(|r| (r, self.mend_need(r, 3))).collect();
        let covered = ways.iter().position(|(_, need)| need.iter().all(|(k, v)| have.get(k).is_some_and(|h| h >= v)));
        ways.into_iter().nth(covered.unwrap_or(0))
    }

    fn makes_one(r: &RecipeDef, item: &str) -> bool {
        r.outputs.len() == 1 && r.outputs.get(item) == Some(&1) && r.creature.is_none()
    }

    fn maker(&self, item: &str) -> Option<&RecipeDef> {
        self.recipes.values().find(|r| Self::makes_one(r, item))
    }

    fn mend_need(&self, r: &RecipeDef, depth: u32) -> Bag {
        let mut need = Bag::new();
        for (k, v) in &r.inputs {
            let n = v.div_ceil(4);
            let inner = self.items.get(k).filter(|d| d.wear > 0.0 && depth > 0).and_then(|_| self.maker(k)).map(|ir| self.mend_need(ir, depth - 1));
            for (ik, iv) in inner.unwrap_or_else(|| Bag::from([(k.clone(), 1)])) {
                *need.entry(ik).or_default() += iv * n;
            }
        }
        need
    }

    /// Catch typos in content once at load time.
    fn check(&self) -> anyhow::Result<()> {
        for (id, a) in &self.affixes.affixes {
            if a.tiers.len() != 4 || a.names.is_empty() || !["prefix", "suffix"].contains(&a.fix.as_str())
                || a.slots.iter().any(|s| !["weapon", "armor", "ward", "tool"].contains(&s.as_str())) {
                anyhow::bail!("affix {id}: needs 4 tiers, a name, prefix or suffix, and slots of weapon, armor, ward, tool");
            }
        }
        for (id, u) in &self.uniques {
            if self.items.get(&u.base).is_none_or(|d| slot(d).is_none()) {
                anyhow::bail!("unique {id}: its base '{}' is no weapon, armor, ward or tool", u.base);
            }
        }
        for (id, p) in &self.paths {
            if self.buildings.get(&p.hall).is_none_or(|b| b.path.as_ref() != Some(id)) {
                anyhow::bail!("path {id}: its hall '{}' is no building on it", p.hall);
            }
        }
        let item = |id: &str, ctx: &str| {
            if self.items.contains_key(id) || id == crate::state::COINS {
                Ok(())
            } else {
                Err(anyhow::anyhow!("{ctx}: unknown item '{id}'"))
            }
        };
        for v in self.explore.veins.iter().map(|v| &v.item).chain(self.explore.relics.iter().map(|r| &r.item)) {
            item(v, "explore.json")?;
        }
        for k in self.explore.caches.iter().flat_map(|c| c.bag.keys()) {
            item(k, "explore.json cache")?;
        }
        for (id, r) in &self.recipes {
            for k in r.inputs.keys().chain(r.outputs.keys()) {
                item(k, &format!("recipe {id}"))?;
            }
            let kit = |st: &String| self.items.values().any(|i| i.serves.as_ref() == Some(st));
            if let Some(st) = r.station.as_ref().filter(|st| !self.buildings.values().any(|b| b.station.as_ref() == Some(*st)) && !kit(st)) {
                anyhow::bail!("recipe {id}: no building or carried kit is a '{st}'");
            }
        }
        for (id, k) in self.items.iter().flat_map(|(id, i)| i.boons.keys().map(move |k| (id, k))).chain(self.recipes.iter().flat_map(|(id, r)| r.boons.keys().map(move |k| (id, k)))) {
            if !BOONS.contains(&k.as_str()) {
                anyhow::bail!("{id}: unknown boon '{k}'");
            }
        }
        for (id, i) in self.items.iter() {
            for k in &i.with {
                item(k, &format!("item {id}"))?;
            }
        }
        for k in self.caravan.sells.keys().chain(self.caravan.port_sells.keys()).chain(&self.caravan.black.wares) {
            item(k, "caravan")?;
        }
        let l = &self.loot;
        for (id, c) in &l.caches {
            for k in c.goods.keys().chain(c.rolls.keys()) {
                item(k, &format!("loot.json cache {id}"))?;
            }
            if let Some(k) = c.guards.iter().find(|k| !self.wild.contains_key(*k)) {
                anyhow::bail!("loot.json cache {id}: unknown guard '{k}'");
            }
        }
        for k in l.fleets.iter().flat_map(|f| f.wants.iter().chain(f.hold.keys().filter(|k| *k != crate::state::COINS))) {
            item(k, "loot.json fleet")?;
        }
        if let Some(r) = l.raids.iter().find(|r| !self.wild.contains_key(&r.kind)) {
            anyhow::bail!("loot.json raid {}: unknown kind '{}'", r.id, r.kind);
        }
        if let Some((id, c)) = self.items.iter().find_map(|(id, i)| i.chart.as_ref().filter(|c| !l.caches.contains_key(*c)).map(|c| (id, c))) {
            anyhow::bail!("item {id}: no cache '{c}' in loot.json");
        }
        for (id, w) in &self.wild {
            for k in w.drops.keys().chain(w.loot.keys()) {
                item(k, &format!("creature {id}"))?;
            }
        }
        for (id, f) in &self.flaws {
            for k in &f.craves {
                item(k, &format!("flaw {id}"))?;
            }
        }
        for (id, s) in &self.spells {
            for k in s.reagents.keys() {
                item(k, &format!("spell {id}"))?;
            }
        }
        for (id, w) in &self.wild {
            for k in w.loot.keys().chain(w.drops.keys()).filter(|k| *k != crate::state::COINS) {
                item(k, &format!("creature {id}"))?;
            }
        }
        for (id, b) in &self.buildings {
            for k in b.cost.keys() {
                item(k, &format!("building {id}"))?;
            }
            if let Some(r) = &b.resource {
                item(&r.item, &format!("building {id}"))?;
            }
            if let Some(p) = b.path.as_ref().filter(|p| !self.paths.contains_key(*p)) {
                anyhow::bail!("building {id}: unknown path '{p}'");
            }
            for r in b.requires.iter().chain(&b.replaces) {
                if !self.buildings.contains_key(r) {
                    anyhow::bail!("building {id}: unknown building '{r}'");
                }
            }
        }
        Ok(())
    }

    pub fn item_name(&self, id: &str) -> String {
        self.items.get(id).map(|i| i.name.clone()).unwrap_or_else(|| id.to_string())
    }

    /// What goods pass for on a stall: a paste garnet for a cut one.
    pub fn sold_as<'a>(&'a self, id: &'a str) -> &'a str {
        self.items.get(id).map(|i| i.passes_for.as_str()).filter(|p| !p.is_empty()).unwrap_or(id)
    }

    pub fn building_name(&self, kind: &str) -> String {
        self.buildings.get(kind).map_or(kind.to_string(), |d| d.name.clone())
    }

    /// What a tool, weapon or armor does, for craft options: " (woodcutting x2)".
    pub fn item_use(&self, id: &str) -> String {
        let Some(i) = self.items.get(id).filter(|i| !i.arm.is_empty()) else { return self.item_use_plain(id) };
        let reach = if i.ranged { ", strikes first from behind your line" } else if i.reach { ", long: strikes in the opening round" } else { "" };
        let mut how = String::from(reach);
        if i.two_hands {
            how += ", two hands: no shield with it";
        }
        if i.parry > 0 {
            how += &format!(", turns blows (+{} guard)", i.parry);
        }
        if i.pierce > 0 {
            how += &format!(", goes through {} of armor", i.pierce);
        }
        if i.hews {
            how += ", hews through shields";
        }
        format!(" ({} weapon{how}){}", i.arm, self.item_use_plain(id))
    }

    fn item_use_plain(&self, id: &str) -> String {
        let Some(i) = self.items.get(id) else { return String::new() };
        if i.treasure && i.blesses {
            // The saints' shrine (devotion 45): a people's fame in its store, or carried, a war band's hallowing.
            format!(" (+{} strength; carried, you and all who fight beside you hit the dead harder and are hit less, as if hallowed; a fight may wear it out; kept in your people's store instead, a treasure: {} renown)", i.power, i.value)
        } else if i.treasure && i.teaches > 0 {
            format!(" (a treasure: {} renown in your people's store; carried, or shelved there by a timber bookcase (join_bookcase, carpentry 20), below {} at {} you learn it twice as fast)", i.value, i.teaches, i.skills.join("/"))
        } else if i.treasure {
            format!(" (a treasure: {} renown in your people's store, half for each more of its kind, or given to another people, you stand {} higher among them)", i.value, (i.value as f32 / crate::actions::STATE_GIFT).round())
        } else if i.voice {
            format!(" (x{} at {}; carried, you lead the faith you keep before any elder: your sermon's words enter its canon every believer reads)", i.work, i.skills.join("/"))
        } else if i.wayside {
            format!(" (x{} at {}; carried, your sermons win souls anywhere people gather, not only in a church, at half a church's odds)", i.work, i.skills.join("/"))
        } else if i.incense > 0 {
            format!(" (burned as you preach: in a church each hearer +{}% likelier won, each believer gives {} coin more; one is spent)", i.incense, i.incense / 5)
        } else if i.burns {
            format!(" (+{} strength, breaks half the fights; a raid with it counts the walls once fewer)", i.power)
        } else if i.venom > 0 {
            format!(" (+{} strength; shot from a {}, the first {} that land each fight carry poison, 1d6 more each, harder by your poisoning; breaks half the fights)", i.power, i.with.join("/"), i.venom)
        } else if i.hallows && i.power > 0 {
            // Never said it guards a crossing, so the League spent salt and coral each voyage (session 1827).
            format!(" (+{} strength; silver, carried, turns back the drowned under your ship on every crossing, and skeletons and the other dead hit you less often and you hit them harder, spending nothing; a fight may wear it out)", i.power)
        } else if i.blesses {
            format!(" (+{} strength; carried, you and all who fight beside you hit the dead harder and are hit less, as if hallowed, spending nothing; a fight may wear it out)", i.power)
        } else if i.delves > 0 {
            format!(" (carried when exploring a ruin, barrow, crypt, abbey or strongroom searched out, finds galleries below no one charted: {} finds there again; reads old writing as a ruin-reader's lens; {}x{} at {}; exploring burns it down fast)", i.delves, if i.trails { "by night shows faint trails, a hidden way found at up to 95%; " } else { "" }, i.work, i.skills.join("/"))
        } else if i.lamp > 0.0 {
            format!(" (carried, you gather by night at x{} pace, not half; a night's gathering may burn it out)", i.lamp)
        } else if i.deft > 0 {
            format!(" (carried, you steal as with +{} stealing: carry off more, pick locks surer; may wear out)", i.deft)
        } else if i.teaches > 0 {
            format!(" (carried, below {} at {} you learn it twice as fast, as beside a master; a job may wear it out)", i.teaches, i.skills.join("/"))
        } else if i.dowses {
            format!(" (carried when exploring, finds a fresh vein where the country is searched out and its last vein dug out; x{} at {})", i.work, i.skills.join("/"))
        } else if i.sees > 0 {
            let hawk = if i.hawks { "; flown, brings down another people's bird loosed from or landing where you stand, and you read its message before it flies on" } else { "" };
            format!(" (carried, shows the other peoples' folk and the beasts within {}h of road, and who comes your way{hawk})", i.sees)
        } else if i.fills > 0 {
            format!(" (left on the ground where the land's {} food is gathered, draws {} of it beside it each dawn, for whoever lifts it)", i.skills.first().map_or("", |s| s.as_str()), i.fills)
        } else if i.shelves {
            " (kept in your people's store at home, the treatises stored there teach each of you there as if carried, and never wear)".to_string()
        } else if i.token {
            // A gold ring read only "for set_garnet_ring, set_toadstone_ring" (session 1630).
            " (a love token: given or sent by bird, its receiver trusts you more, up to fondness, and keeps it)".to_string()
        } else if i.credence > 0.0 {
            format!(" (given unmasked to one of another people, read and spent: you stand {:.0} better among their people, up to {})", i.credence,
                if i.embassy { "their inner circle, so spying there shows their secret allies and council" } else { "trusted, so spying there shows their aims and each one's plan" })
        } else if i.stores > 0 {
            format!(" (kept in your people's store, keeps {} of its food from rotting)", i.stores)
        } else if i.sails {
            // "seafaring x3.2" read as a fishing tool: two galleys and three cogs lay unbought at Spice
            // Isle while the League's sailors went by skiff (session 1855).
            let from = if i.handles > 0 { format!(", sailed from {} {}", i.skills.join("/"), i.handles) } else { String::new() };
            format!(" (a ship{from}: crosses the sea lanes at x{} pace, a skiff x1.5, and explores the sea {:.0} levels deeper; in your people's store, their wagons sail at its pace)", i.work, (i.work - 1.0) * 5.0)
        } else if i.work > 0.0 {
            let carry = if i.carry > 0 { format!("; carried, your pack holds weight {} more", i.carry) } else { String::new() };
            let carry = if i.assays { format!("{carry}; carried, investigating can name who slipped poison or a draught into someone's food unseen") } else { carry };
            let carry = if i.audits { format!("{carry}; carried, investigating works out an unseen theft from you or your people's store this week wherever you stand, not only where it was done") } else { carry };
            let carry = if i.attests { format!("{carry}; carried, a notice where you stand or a bird's message to you under a counterfeit seal shows whose hand truly wrote it, and a forged letter's amends do not take") } else { carry };
            let carry = if i.veils { format!("{carry}; carried, a war swarm does not sting you or drive you off") } else { carry };
            let carry = if i.cloaks { format!("{carry}; worn, bandits and beasts lying in wait pass you over (not the dead)") } else { carry };
            let carry = if i.spares > 0.0 { format!("{carry}; carried, of what you gather by it only {:.0}% is drawn from the land, the rest grows back", (1.0 - i.spares) * 100.0) } else { carry };
            let carry = if i.pries > 0.0 { format!("{carry}; carried, prying into someone succeeds +{:.0}% likelier{}", i.pries * 100.0, if i.hushed { ", and a failed pry is never caught" } else { "" }) } else { carry };
            let carry = if i.charm > 0 { format!("{carry}; dabbed on as you open a talk, +{} charisma in its persuasion roll", i.charm) } else { carry };
            let carry = if i.dazzles { format!("{carry}; carried, while you perform every eye is on your dance: a thief at work where you stand is three times harder to catch, not twice") } else { carry };
            let carry = if let Some(st) = &i.serves { format!("{carry}; carried, serves as a {st} where none stands") } else { carry };
            let carry = match self.items.iter().find_map(|(k, d)| d.found.as_ref().filter(|f| f.tool == id).map(|f| (k, f))) {
                Some((k, f)) => format!("{carry}; carried, gathering {} from skill {} may turn up a {}", f.with.join("/"), f.min_skill, self.item_name(k)),
                None => carry,
            };
            format!(" ({} x{}{carry})", i.skills.join("/"), i.work)
        } else if i.power > 0 && !i.with.is_empty() {
            // The oiled hone's label named all 15 weapons it fits, the 23rd option of a smith's prompt
            // at some 450 characters (session 552): past four, two are named and the rest by kind.
            let mut with: Vec<String> = i.with.iter().take(if i.with.len() > 4 { 2 } else { 4 }).map(|w| self.item_name(w)).collect();
            if i.with.len() > 4 {
                let mut arms: Vec<&str> = i.with[2..].iter().filter_map(|w| self.items.get(w)).map(|d| d.arm.as_str()).collect();
                arms.sort();
                arms.dedup();
                with.push(format!("one of {} other {} weapons", i.with.len() - 2, arms.join("/")));
            }
            format!(" (+{} strength on top of your weapon while you carry a {}; a fight may spend one)", i.power, with.join(" or "))
        } else if i.bane && i.kind == "ward" {
            let bays = if i.alarm > 0.0 { format!("; kept in a stockpile, home or pack it bays when a thief reaches in, +{:.0}% likelier caught", i.alarm * 100.0) } else { String::new() };
            format!(" (+{} strength; at your heel, rats, wolves, bears and other beasts hit you less often and you hit them harder, spending nothing{bays}; a fight or a thief may wear it out)", i.power)
        } else if i.bane {
            " (carried, rats, wolves, bears and other beasts hit you less often and you hit them harder; a fight with beasts spends one)".into()
        } else if i.steels {
            let how = if i.kind == "ward" { format!("+{} strength; ", i.power) } else { String::new() };
            let cost = if i.kind == "ward" { "spending nothing; a fight may wear it out" } else { "a fight with trolls spends one" };
            format!(" ({how}carried, trolls hit you less often and you hit them harder; {cost})")
        } else if i.power > 0 && i.kind == "ward" {
            format!(" (+{} strength on top of weapon, armor and shield; a fight may burn it down)", i.power)
        } else if i.needle {
            format!(" (+{} strength, a small blade; carried, a sleeping draught goes in by a prick, not food: half as often seen, and no clear head tastes it)", i.power)
        } else if i.power > 0 && i.light {
            format!(" (+{} strength; a small blade, the one to strike from hiding with)", i.power)
        } else if i.power > 0 && i.tight {
            format!(" (+{} strength, light; bolts, stilettos and picks go through none of it)", i.power)
        } else if i.power > 0 && i.bulk > 0 {
            format!(" (+{} strength; heavy ({}): unless heavy work or arms have hardened you, you are likelier caught stealing, miss more and run slower in it)", i.power, i.bulk)
        } else if i.power > 0 {
            format!(" (+{} strength)", i.power)
        } else if i.drunk > 0 {
            format!(" (quenches {} when no other drink is at hand; {}drunk {}h, tongue loose, then hungover {}h: work x{HANGOVER})", i.thirst, if i.boons.is_empty() { String::new() } else { boons_text(&i.boons) + ", but " }, i.drunk, i.drunk + 12)
        } else if i.mess {
            format!(" (feeds {}, keeps for weeks; carried, it feeds anyone of your people beside you who has nothing to eat: a band's provisions)", i.hunger)
        } else if !i.boons.is_empty() && i.thirst > 0 {
            format!(" (quenches {}, then {})", i.thirst, boons_text(&i.boons))
        } else if !i.boons.is_empty() {
            format!(" (feeds {}, then {})", i.hunger, boons_text(&i.boons))
        } else if i.hunger > 0 && i.kind == "food" {
            format!(" (feeds {}{})", i.hunger, if i.spoils < 0.05 { ", keeps for days" } else { "" })
        } else if i.spoils > 0.0 && i.hunger == 0 && i.thirst == 0 {
            // Weevils in milled flour: Edda sat on 4962 of it in w1, session 140.
            format!(" (goes bad, {:.0}% a day)", i.spoils * 100.0)
        } else if i.rams {
            " (a raid with it batters their strongest wall a level down first, win or lose; a level-1 wall falls; used up)".into()
        } else if i.screens {
            " (a raid with it counts their guards half; used up)".into()
        } else if i.smoke > 0.0 {
            let drowse = if i.drowses > 0.0 { format!("; lit over the sleeping Old Wyrm as you lift from its hoard, {:.0}% less chance it wakes, one a lift", i.drowses * 100.0) } else { String::new() };
            format!(" (carried, +{:.0}% to get away when you run from a fight, cut off far less; a getaway spends one; broken as your company steals in or sets a fire by dark, it hides you x{:.1}, spent{drowse})", i.smoke * 100.0, 1.0 + 2.0 * i.smoke)
        } else if i.tangles {
            " (carried, thrown as a fight with people opens at the foe likeliest to run: struck, they get away a third as often, smoke or not; a throw spends one)".into()
        } else if i.scales {
            " (a raid with it counts the walls once, not x3)".into()
        } else if i.pumps > 0 {
            format!(" (carried, or in the store of the people whose home burns, an hour of dousing counts {} hands, no water needed)", i.pumps)
        } else if i.picks > 0 {
            format!(" (steal x{} from a stockpile; lost if caught)", i.picks)
        } else if i.rouses {
            " (carried, turns one poison, draught or fever slipped into your food; held under the nose of someone asleep here (tend), wakes them; used up)".into()
        } else if i.stops_ears {
            " (carried, a lullaby sung where you stand does not put you to sleep; that song spends one)".into()
        } else if i.wards_poison && i.wards_fever {
            format!(" (heals {}; carried, or one each in the store at home, keeps off one fever caught from the sick; carried, turns one poison, draught or fever slipped into your food)", i.heal)
        } else if i.wards_poison {
            " (carried, turns one poison, draught or fever slipped into your food)".into()
        } else if i.steadies {
            " (carried, a drunkard takes it instead of the drink when the thirst comes: the hands steady a day, with no drunkenness, blurted secret or broken vow; used up)".into()
        } else if i.passes_hold && i.pass_of.is_some() {
            " (carried, the next minions of the people whose mark it bears who would fall on you while holding a place let you pass; used up)".into()
        } else if i.passes_hold {
            " (carried, the next minions holding a place who would fall on you read its seal and let you pass; used up)".into()
        } else if i.forges {
            " (carried, a notice you post or a message you send by bird can go under someone else's name and seal, as: them; a sleuth may see the hand is wrong; used up)".into()
        } else if i.false_coin && i.face > 1 {
            format!(" (carried, pays as {} coins when you buy at a stall, a pack or the caravan, if the cost leaves room for it; a seller whose investigation beats your forgery by 10, or the caravan's assayer under forgery 10, sees it false and will not sell)", i.face)
        } else if i.false_coin {
            " (carried, pays as a coin when you buy at a stall, a pack or the caravan, before your real coins; a seller whose investigation beats your forgery by 10, or the caravan's assayer under forgery 10, rings it false and will not sell)".into()
        } else if i.brands {
            format!(" (pressed on someone asleep or senseless here, all who meet them take them for a caught thief for a week, guilty or not; each branding may crack it, {:.0}%)", i.wear * 100.0)
        } else if i.files_bars {
            " (handed to someone held in a gaol, they file through the bars and slip out within the hour; the gaolers take it off whoever is brought in with one)".into()
        } else if i.excuses {
            " (carried, the next time you are caught stealing from a store or a pack you show it and walk off unpunished, empty-handed; used up)".into()
        } else if i.hides > 0 {
            format!(" (kept in a stockpile, home or pack, it hides the {} dearest things there from a thief, who finds only the rest; carried, from one who beats and robs you too{}; not spent)", i.hides,
                if i.wear > 0.0 { format!(", unless they find it: {:.0}% of the time", i.wear * 100.0) } else { String::new() })
        } else if i.keeps {
            " (carried, the food in your pack rots a quarter as fast; a day spends one)".into()
        } else if i.scrubs {
            " (carried, keeps off one fever, and a thief a dye-snare bursts on washes the black off before anyone sees; each wash spends one)".into()
        } else if i.wards_fever {
            " (carried, keeps off one fever, caught or slipped in food)".into()
        } else if i.hallows {
            " (carried, skeletons and the other dead hit you less often and you hit them harder; a fight with the dead spends one)".into()
        } else if i.fever {
            " (slipped into food, gives a fever)".into()
        } else if i.unbinds {
            " (coated on a blade, its blows bite only the dead, 2d6 more each; the living spend none of it)".into()
        } else if i.stills {
            format!(" (lit before one of the dead, they lie still {}h and can be robbed or bound)", i.sleep)
        } else if i.sleep > 0 {
            format!(" (slipped into food, sleeps them {}h)", i.sleep)
        } else if i.harm > 0 {
            let cling = if i.clings > 0 { format!(", clinging {} blows longer", i.clings) } else { String::new() };
            format!(" (slipped into food or coated on a blade, harm {}; a blade's bite {}d6{cling})", i.harm, 1 + i.harm / 50)
        } else if i.belt > 0 {
            format!(" (worn, whoever beats and robs you in a fight leaves you {} coins, unless they find it: {:.0}% of the time)", i.belt, i.wear * 100.0)
        } else if i.coffer {
            " (carried, only a thief with lockpicks can take your coins, and each picking breaks one)".into()
        } else if i.locks && i.tumblers > 0 {
            format!(" (deposit in your people's stockpile or keep at home: only a thief with lockpicks can rob it, and their stealing and picks must reach {} to be sure of it; each picking breaks one)", i.tumblers + 11)
        } else if i.locks {
            " (deposit in your people's stockpile: only a thief with lockpicks can rob it, and each picking breaks one)".into()
        } else if i.opens > 0.0 {
            let fever = if i.curses { " and a fever" } else { "" };
            format!(" (given to someone, it springs as they open it, unless they spot the latch or are of the giver's own people, who are warned: {:.0} harm{fever}, and is spent; spotted, they keep it shut and may pass it on)", i.opens)
        } else if i.trap > 0.0 {
            // The hive-box's note in items.json was never read: nobody was told what it was for.
            let fever = if i.curses { " and a fever" } else { "" };
            let hoard = match i.decoy { Some(p) if p > 0 => format!("; a hoarder raiding the store grabs it first and drops {p}% of his hoard"), _ => String::new() };
            format!(" (kept in a stockpile, home or pack, it springs on a thief who reaches in, or left on the ground on whoever lifts it, and does not spot it: {:.0} harm{fever}, nothing taken, and is spent; one who spots it takes it{hoard})", i.trap)
        } else if i.tallies {
            let names = if i.ledgers { "; carried or kept there, whoever takes coins from it unseen is named at once, and may be seized for it, unless a wary thief spots it and takes it too" } else { "" };
            format!(" (deposit in your people's stockpile: it counts what each of you takes out less what each puts in, in coins' worth, and all your people see the count at night; taken out, its count is wiped{names})")
        } else if i.ledgers {
            " (carried or in your people's stockpile, whoever takes coins from it unseen is named to you at once, and may be seized for it; a wary thief may spot it and take it too)".into()
        } else if i.stains {
            " (carried or in a stockpile, a thief who takes from it unseen is stained and known as a thief for a week, unless they spot it; one bursts each theft)".into()
        } else if i.wakes > 0.0 {
            format!(" (carried while you sleep, wakes you {:.0}% of the time when someone steals up to strike or rob you: no sure blow, and you fight, run or yield; {})", i.wakes * 100.0, if i.wear > 0.0 { format!("breaks {:.0}% of the times it wakes you", i.wear * 100.0) } else { "spent when it wakes you".into() })
        } else if i.alarm > 0.0 && i.wear > 0.0 {
            format!(" (kept in a stockpile, home or pack, it bays when a thief reaches in: +{:.0}% likelier caught, watched or not; it is not spent, but a thief may do for it, {:.0}% a try)", i.alarm * 100.0, i.wear * 100.0)
        } else if i.alarm > 0.0 {
            format!(" (carried or in a stockpile, a thief reaching in is +{:.0}% likelier caught, watched or not; each try springs one)", i.alarm * 100.0)
        } else if i.dice > 0.0 {
            format!(" (throw dice for coins with those here: wins {:.0}% of throws{})", i.dice * 100.0, if i.dice > 0.5 { "; loaded, so a sharp eye may spot it" } else { "" })
        } else if i.pries > 0.0 {
            format!(" (carried, prying into someone succeeds +{:.0}% likelier{}; a pry may wear it out, {:.0}%)", i.pries * 100.0, if i.hushed { " and a failed pry is never caught" } else { "" }, i.wear * 100.0)
        } else if i.tames > 0.0 {
            format!(" (carried, taming a wild beast succeeds +{:.0}% likelier; a try may wear it out, {:.0}%)", i.tames * 100.0, i.wear * 100.0)
        } else if i.mends > 0.0 {
            let road = if i.bears > 0.0 { format!(", each hour on the road {:.0}", i.bears) } else { String::new() };
            format!(" (only below health {:.0}: carried by the hurt or one beside them, rest mends {:.0} more an hour{road}; you bear along a friend lying senseless, or resting hurt when bound for an infirmary; wears out {:.0}%)", crate::state::HURT, i.mends, i.wear * 100.0)
        } else if i.lulls > 0.0 {
            format!(" (carried by you or one beside you, all asleep here rest {:.1} an hour (one's home 3, bare ground 1.5); a sleep may wear it out, {:.0}%)", i.lulls, i.wear * 100.0)
        } else if i.loosens > 0 {
            format!(" (slipped into someone's cup, for {}h prying into them hardly fails, is never caught and finds even an aim kept in cipher, and one who has confessed so may be won to a preacher's faith in a church from any other)", i.loosens)
        } else if i.ciphers && i.seals {
            " (carried, your secret aim, wedding and people's secret pacts are kept in cipher: nobody prying into you finds them, unless drink has loosened your tongue; kept in your people's store, so are its pacts and weddings from any spy; carried when you send a bird, a hawk that brings it down reads nothing of it; one carrying a wheel reads them all; not spent)".into()
        } else if i.ciphers {
            " (carried, your secret aim is kept in cipher: nobody prying into you finds it, unless drink has loosened your tongue; not spent)".into()
        } else if i.seals {
            " (kept in your people's store, your secret alliances and weddings are in cipher: prying or spying finds them only with a cipher wheel in hand, or from a drunk tongue; not spent)".into()
        } else if !i.stands_for.is_empty() {
            format!(" (worked into a building, stands for {}, and weighs {})", self.bag_text(&i.stands_for), i.weight)
        } else {
            // A material few recipes take says which, so its maker knows why to make it.
            let uses: Vec<&str> = self.recipes.iter().filter(|(_, r)| r.inputs.contains_key(id)).map(|(k, _)| k.as_str()).collect();
            // A rite's one good says what the rite does: no fire-baskets were forged in a winter of 77 days at
            // half growth, as the smiths' nights read only "(for kindle_fire_baskets)" (session 1567).
            let rite = match uses[..] { [u] => self.recipes[u].rite.as_ref().map(|x| x.text()).filter(|t| !t.is_empty()).map(|t| format!(" by {}: {t}", self.recipes[u].skill)), _ => None };
            if i.kind == "material" && (1..=3).contains(&uses.len()) { format!(" (for {}{})", uses.join(", "), rite.unwrap_or_default()) } else { String::new() }
        }
    }

    pub fn bag_text(&self, bag: &Bag) -> String {
        if bag.is_empty() {
            return "nothing".into();
        }
        // Rolled pieces of one name are counted together: Nick's pack read "1 iron tools of the Mule"
        // ten times among 27 rolled tools, and he sold by guessed counts (session 2344).
        let mut out: Vec<(String, u32)> = Vec::new();
        for (k, v) in bag {
            let name = self.item_name(k);
            match out.iter_mut().find(|(n, _)| *n == name) {
                Some(e) => e.1 += v,
                None => out.push((name, *v)),
            }
        }
        out.iter().map(|(n, v)| format!("{v} {n}")).collect::<Vec<_>>().join(", ")
    }
}

/// Loads world.json and checks that every name in it is known; Logos edits it
/// between sessions, and a typo would otherwise panic mid-play.
pub fn load_world_def(dir: &Path, content: &Content) -> anyhow::Result<WorldDef> {
    let def: WorldDef = read(&dir.join("world.json"))?;
    // A fold renames its good wherever the name stands in a saved world: the wheelbarrow's ("barrow" ->
    // "cart", Nov 10 2026) made Old Barrow the place "cart" and every barrow's kind "cart"; each later
    // fold laid Old Barrow's six roads again (18 of each by session 1430) and no barrow-dead rose.
    if let Some(k) = content.retired.keys().find(|k| def.places.contains_key(*k) || def.places.values().any(|p| p.kind == **k)) {
        anyhow::bail!("retired.json: '{k}' is also a place or a kind of place in world.json, and folding it would rename that in every saved world; leave this good unfolded");
    }
    // A new good or recipe given an old folded id is folded away on every load: the path openings of
    // Nov 2026 (horn_bow, brigandine, theriac, compound_theriac, lace_lamellar) would have turned into
    // a longbow, mail, hartshorn salts the first time anyone made them, and never counted as made.
    if let Some(k) = content.retired.keys().find(|k| content.items.contains_key(*k) || content.recipes.contains_key(*k) || content.buildings.contains_key(*k)) {
        anyhow::bail!("retired.json: '{k}' is folded away, yet content still defines it; drop the fold or give the new one another id");
    }
    let place = |p: &str, ctx: &str| if def.places.contains_key(p) { Ok(()) } else { Err(anyhow::anyhow!("world.json {ctx}: unknown place '{p}'")) };
    let item = |i: &str, ctx: &str| if content.items.contains_key(i) || i == crate::state::COINS { Ok(()) } else { Err(anyhow::anyhow!("world.json {ctx}: unknown item '{i}'")) };
    for (a, b) in &def.routes {
        place(a, "route")?;
        place(b, "route")?;
    }
    for (id, p) in &def.places {
        for b in &p.buildings {
            if !content.buildings.contains_key(b) {
                anyhow::bail!("world.json place {id}: unknown building '{b}'");
            }
        }
        for r in &p.resources {
            item(&r.item, &format!("place {id}"))?;
        }
    }
    for (id, f) in &def.factions {
        place(&f.home, &format!("faction {id}"))?;
        for i in f.stockpile.keys() {
            item(i, &format!("faction {id}"))?;
        }
    }
    for (id, c) in &def.characters {
        place(&c.place, &format!("character {id}"))?;
        if !def.factions.contains_key(&c.faction) || !def.species.contains_key(&c.species) {
            anyhow::bail!("world.json character {id}: unknown faction '{}' or species '{}'", c.faction, c.species);
        }
        for i in c.inventory.keys() {
            item(i, &format!("character {id}"))?;
        }
    }
    for (id, r) in &content.recipes {
        if let Some(k) = r.creature.as_ref().filter(|k| !def.creatures.contains_key(*k)) {
            anyhow::bail!("recipe {id}: unknown creature '{k}'");
        }
    }
    for m in &def.start_creatures {
        place(&m.place, "start creature")?;
        if !def.creatures.contains_key(&m.kind) || !def.factions.contains_key(&m.faction) {
            anyhow::bail!("world.json start creature: unknown kind '{}' or faction '{}'", m.kind, m.faction);
        }
    }
    Ok(def)
}
