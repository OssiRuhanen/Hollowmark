// The wiki: how the valley works. The tables are read from the game's own
// content files, so what Logos adds shows here at once; the rules are written
// out by hand from the engine and name its numbers.

const WIKI_FILES = ["items", "recipes", "buildings", "explore", "creeds", "sigils", "world", "caravan", "professions"];
let wiki = null;

async function loadWiki() {
  const got = await Promise.all(WIKI_FILES.map((f) => fetch(`content/${f}.json`, { cache: "no-cache" }).then((r) => (r.ok ? r.json() : null)).catch(() => null)));
  wiki = Object.fromEntries(WIKI_FILES.map((f, i) => [f, got[i]]));
}

const wname = (id) => wiki.items?.[id]?.name || id.replace(/_/g, " ");
const wbag = (b) => Object.entries(b || {}).map(([k, n]) => `${n} ${esc(k === "coins" ? "coins" : wname(k))}`).join(", ") || "—";
const people = (ids) => (ids || []).map((f) => esc(state?.factions?.[f]?.name || f)).join(", ");

function itemEffect(d) {
  const e = [];
  if (d.hunger) e.push(`feeds ${d.hunger}`);
  if (d.thirst) e.push(`quenches ${d.thirst}`);
  if (d.heal) e.push(`heals ${d.heal}`);
  if (d.work) e.push(`${(d.skills || []).join("/")} ×${d.work}`);
  if (d.power) e.push(`+${d.power} strength${d.kind === "armor" ? " (armour)" : ""}${d.light ? ", a small blade for backstabs" : ""}`);
  if (d.picks) e.push(`steal ×${d.picks} from a stockpile`);
  if (d.sleep) e.push(`sleep ${d.sleep}h when slipped into food`);
  if (d.harm) e.push(`${d.harm} harm when slipped into food`);
  if (d.fever) e.push("brings on a fever");
  if (d.carry) e.push(`+${d.carry} pack room`);
  if (d.scales) e.push("scales walls in a raid");
  if (d.locks) e.push("locks a stockpile");
  if (d.spoils) e.push(`rots ${Math.round(d.spoils * 100)}% a day`);
  if (d.wear) e.push(`${Math.round(d.wear * 100)}% to break per use`);
  if ((d.weight || 1) !== 1) e.push(`weight ${d.weight}`);
  return e.join("; ");
}

function buildingEffect(d) {
  const e = [];
  if (d.storage) e.push(`+${d.storage} stockpile room a level (at home)`);
  if (d.housing) e.push(`houses ${d.housing} (at home)`);
  if (d.defense) e.push(`+${d.defense} defence`);
  if (d.plots) e.push(`takes no plot, opens ${d.plots}`);
  if (d.minion_capacity) e.push(`keeps ${d.minion_capacity} minions`);
  if (d.station) e.push(`workshop: ${esc(d.station)}`);
  if (d.resource) e.push(`yields ${d.resource.regen_per_day} ${esc(wname(d.resource.item))} a day (holds ${d.resource.max})`);
  return e.join("; ");
}

const table = (head, rows) => `<table class="wiki"><thead><tr>${head.map((h) => `<th>${h}</th>`).join("")}</tr></thead><tbody>${rows.map((r) => `<tr>${r.map((c) => `<td>${c}</td>`).join("")}</tr>`).join("")}</tbody></table>`;

const RULES = [
  ["Days and needs", `
    <p>An hour passes each turn; people sleep from 22:00 to 06:00. Who chose to craft, gather or rest keeps at it, up to four hours, until someone comes, speaks or deals with them, trouble starts beside them, they grow hungry, thirsty or hurt, or a goal is met. Hunger and thirst rise through the day; at 100 a person loses 4 health an hour and can die. They eat and drink by themselves from what they carry, so carry food and water: setting off hungry or thirsty with none, one is warned how long until one starves, and the hungry with none are told how many hours they have to live and how far the nearest food or water is. A full pack never keeps the hungry from gathering a meal where food grows. Food rots a little each day. The undead neither eat nor drink.</p>
    <p>Each night a person thinks over the day: memories, lessons, feelings about others, goals and a plan for tomorrow. By day they may rewrite the rest of that plan as things change. What is older than a few days lives on in their own story, which they rewrite each night; the work of a trade they do not follow they see only by its count, until they choose to study it or take the trade up.</p>`],
  ["Skills", `
    <p>A skill's level is the square root of the hours practised: 1 hour gives level 1, 4 hours level 2, 100 hours level 10. Doing the work is the only way to learn it, and practice teaches as much up to level 80; past it, steeply less (a third as much at 88, a sixth at 100). A level in the 40s takes about a week of steady work, one past 90 months.</p>
    <p>A skilled hand works faster: ×(1 + 0.5 × √level), so level 9 works 2.5 times as fast as a novice, level 25 3.5 times, level 100 6 times. Tools multiply that for the skills they serve.</p>
    <p>A mind holds 700 levels in all (seven skills at 100). Past that, the skill used longest ago fades a level at a time. The day view names the best hand at each skill in the valley.</p>
    <p>Recipes climb in tiers of 5 levels of their skill: basic materials and the simplest goods at 0, better ones at 5, 10, 15, 20 and 25, and master work at 30 or more. A novice smith forges daggers and hoops; tools want smithing 5, a sword 10, mail 15, a star-iron blade 20.</p>
    <p>Notable skills: <b>stealth</b> (learnt by stealing and slipping doses; divides the chance of being caught by 1 + 0.1 × level), <b>stealing</b> (how much one theft carries off), <b>investigation</b> (tracing unseen thefts), <b>performing</b>, <b>exploring</b>, <b>building</b> (some buildings need a level to start), the weapon skills <b>blades</b>, <b>axes</b>, <b>spears</b>, <b>archery</b> and <b>throwing</b>, <b>necromancy</b>, <b>forgery</b>.</p>`],
  ["Professions", `
    <p>Each person follows two professions, chosen at night and kept at least 3 days before changing them. A profession gives a person a direction, not a bonus: every skill grows the same for everyone, and anyone may use and learn any skill. Talk, trade, gifts, orders, councils and scheming are everyone's.</p>
    <p>Only a <b>builder</b> lays foundations and raises a building a level; anyone may work on a construction and bring it materials. Only the Brotherhood of Thieves may take up <b>thief</b>; anyone else may still steal now and then (once a week).</p>`],
  ["Carrying and stores", `
    <p>A pack carries weight 100 (stone, ore, iron and armour weigh 2, coins nothing); a handcart adds more. What does not fit goes home to one's people's stockpile, or lies on the ground at home when it is full.</p>
    <p>A people's stockpile at its home holds 60 goods plus 2000 for each storehouse level. Any member may take from it or store in it, though one always keeps 10 coins and 2 food in one's pack; a withdrawal takes what it holds of what was asked.</p>
    <p>A stall sells one's goods at one's own prices while one is away (it holds weight 300) and keeps the coins in its till.</p>`],
  ["Trade and money", `
    <p>People give, trade (answered at once; a trade may be a debt paid later) and buy from stalls. A caravan comes every 4 days for 36 hours, to the Crossroads and Ashford in turn, with a purse of 1,200 coins: it buys anything of worth, paying less for each one it takes, and sells its own wares. Coins enter the valley mostly through it.</p>
    <p><b>Trading</b> is a skill, learnt by every trade: the caravan pays a practised trader more and asks less (30% at level 9, twice at 100), but never pays as much as it asks. A middleman makes his coin by buying cheap from makers and selling dear at a stall, on an order or to the caravan.</p>
    <p>Talk at an inn or the Crossroads tells who carries a heavy purse (300 coins or more) and where they were last seen, and who has a bad name (broken deals, theft, plunder) or a good one. A name is made by deeds: a broken debt costs 3, being caught stealing 5, a robbery 2.</p>
    <p>Anyone may <b>order</b> goods they cannot make or would rather not: from a maker by name, anywhere in the valley, or on the board where they stand for anyone. The pay leaves their purse at once and goes to whoever delivers, in person or at the place of the order, where goods for someone away wait for them. One keeps at most three orders and may call one off for the pay back.</p>
    <p>Anyone may <b>perform</b> for those awake nearby, twice a day: each who enjoys it (50% + 5% a performing level) trusts the performer more and tips a coin or two, but never more than a tenth of their purse, and nothing when hungry. A bone flute moves 1.8 times the crowd and the hat, a lute 2.5 times, and while anyone performs, a thief there is half as likely to be caught.</p>`],
  ["Theft, poison and investigation", `
    <p>A brother of the Brotherhood of Thieves may steal from someone or a stockpile here once a day, anyone else once a week (caught or not; until then stealing is not offered at all): 4 items or 10 coins, 10% more for each level of <b>stealing</b> (learnt by every theft, caught or not), and lockpicks or skeleton keys multiply what can be taken from a stockpile. A thief who reaches for what is not there (coins from an empty treasury) grabs the goods worth most there instead. Stealing decides how much one gets away with; <b>stealth</b> whether one is caught. The chance of being caught is 10% + 15% for each other person awake here + 35% if the victim is awake (at most 90%), divided by one's cloak and stealth, and by 1.5 for each brother keeping watch. Caught, the thief is named to all here, loses their picks, pays the victim what they reached for (as far as their purse goes), and is known for a week: everyone who meets them sees "caught stealing" by their name. One caught robbing their own people's store is barred from it for that week. The wronged trust them less. Where a <b>gaol</b> stands (a people builds one at its place: stone, planks, iron and two fetters), one caught stealing there who does not slip away (10% + 2% a stealth level, at most half) is held a day and an hour more for every coin of what they reached for (at most a month), fed but unable to do anything, and their own people hear of it; anyone there may pay its people their bail (40 coins and twice what they reached for), or a friend with lockpicks break them out, at the risk of being held in their place. One who has worked out a theft by investigation may seize its thief at a gaol and put them in it.</p>
    <p>An iron padlock in a stockpile, a coffer carried for coins and a home's own door are <b>locks</b>: only a thief with lockpicks tries them, and the picks open each lock 40% of the time + 5% a stealing level (at most 95%); a lock that holds turns the thief away empty-handed, the try spent. Bells in a store, a stash or a pack ring when a thief reaches in. A <b>spring trap</b> (forged from an iron ingot and hoops, smithing 6) set in a stockpile, one's home or one's pack springs on a thief who does not spot it (10% + 5% a stealth level, at most 80%): 30 harm, never to death, and nothing taken; a thief who spots it takes it. Either way the trap is used up.</p>
    <p>Poisons and sleeping draughts are slipped into someone's food; unseen, the victim only falls sick or asleep. A fever (from a draught or the wasting curse) costs 2 health an hour until it is tended with a healing item or breaks after two days, but never takes anyone below 10; nobody falls ill by chance. The undead eat nothing, so nothing can be slipped to them. <b>Poisoning</b>, learnt by slipping and coating, makes a dose bite 5% harder a level and harder to notice.</p>
    <p>A <b>backstab</b> is a thief's art: it wants stealth 10 and a small blade (an iron dagger, a seax, a thieves' stiletto). It strikes at an enemy, or someone one bears a grudge against, from hiding, with that blade. If no one awake sees it coming (the same odds as a theft, cut by cloak, stealth and brothers on watch), the first blow lands before the one attacked can fight, run or yield: the better of two d20, the weapon's dice plus 1d6 and 1d6 more for every 3 levels of stealth, and on a sleeper it cannot miss. Seen, it is an open fight.</p>
    <p>A weapon may be <b>coated</b> with a poison (1h): its next 3 blows that land, 1 more for every 5 levels of poisoning, deal 1d6 more each.</p>
    <p>A theft nobody saw leaves a clue at the place for a week. Anyone there not of the thief's own people (they know that work already) may <b>investigate</b> (2h): the chance is 35% + 6% an investigation level − 4% a level of the thief's stealth (10–90%). Success tells the investigator alone who stole what; failure gives a hint.</p>
    <p><b>Lies and masks.</b> At an inn or a crossroads anyone may <b>spread a rumour</b> (1h, once a day), true or false, about anyone: for two days whoever passes hears it as talk, without its teller, unless their investigation beats the teller's performing by more than 5. A scribe cuts <b>counterfeit seals</b> (forgery 0: parchment, beeswax and dye make 2), each of which puts one notice on a board or one bird's message under another living person's name. With a <b>mummer's mask</b> or a <b>masquer's visor</b> one may go masked for 8 hours under any name, even a real one, as one of any people or as a stranger: others here see that name and people and an alias (stranger1234) that leads to the wearer, their trust in the face behind it is hidden, and deeds are told under the mask. One whose investigation beats the wearer's better of performing and stealth by more than 5 sees through it. Caught stealing or poisoning, the mask is torn off; taking it off shows all present who it was.</p>`],
  ["Building", `
    <p>A building takes a plot at its place, except walls and halls that open plots. One may lay a foundation for free and put the materials in as the work goes, or start with everything in hand. Levels (up to 3) multiply what a building gives, cost and work.</p>
    <p>A building is its people's, and they defend it; a builder may also build it for one of them (themselves or another), whose it then is, its materials coming from packs rather than the common store. An owner sets who may use it (anyone, their people, or themselves alone), a fee for each use (a craft at its station, a gathering from its yield), the wage its repairers are paid, and a price at which any of their people may buy it; they alone tear it down. A common building's terms, and its sale to one of its people, are the council's vote (a lone ruler sets them); its fees go to the treasury. One who dies leaves what they owned to the kin who comes after them, or, if none comes within a week (a player's character has none), to their people in common; one who leaves the valley or their people gives it back to them.</p>
    <p>Buildings wear 1 point a day from 100; below 50 a station works at half speed and a farm or well yields half. A builder repairs one of their people's buildings (about 5 points an hour, more with skill and tools), using a twentieth of its cost for a full mending, and is paid the wage by the hour from its owner's purse or, for a common one, the treasury, as far as they hold coins. A building worn to nothing that nobody has worked at, gathered from or mended for 30 days falls to ruin, half of what it was built of left in the rubble; defences, halls that keep minions or open plots, and stores and homes at their people's home never fall.</p>
    <p>Storehouses, houses and crypts count only at their people's home. An enemy's building away from its people's home, with none of its people awake there and none of their guards holding the place, can be burnt down (4h); the burner carries off half its materials.</p>
    <p>A building nobody needs is <b>idle</b>: a second station beside a better or older one open to all for nothing, a well, farm or other source nobody has worked for a week, a house or crypt while no newcomers come (the valley holds 10 or more). Anyone, of any people, may pull an idle building down in 2 hours and carry off half its materials (the rest lies on the ground); its plot is freed, and if it was another people's, they trust the one who did it less. Walls, storehouses, defences and halls that keep minions are never idle, nor is anything someone owns.</p>
    <p>One may take an empty house (a crypt for the dead) of one's people as one's own <b>home</b>, free, or build one for oneself; one each. A home keeps a stash of goods and coins, weight 200 a level, that only its owner opens; a thief with lockpicks may break in. Standing at it, its owner works from it as from the pack: crafting and building draw on its goods, buying, paying and trading draw on its coins, and the coins earned there go into it; coins are taken out only to be carried away. When its owner leaves their people or dies with no kin to come after them, the stash goes into their people's store. The Brotherhood of Thieves hold everything in common: no brother has a home of his own.</p>`],
  ["Fighting", `
    <p>Every weapon is fought with its own skill: swords, daggers and knives with <b>blades</b>; axes, flails and picks with <b>axes</b>; spears, scythes and harpoons with <b>spears</b>; bows and crossbows with <b>archery</b>; firepots and other pots with <b>throwing</b>. A swordsman forges their own at a forge, burning whetstones: a bone-hilted seax (blades 5), a small blade that also speeds cooking and leatherwork, a falchion (10), a bone-gripped backsword (15), an arming sword of valley steel (20) and the tempered longsword (25). One fights with the strongest weapon one carries, and a fight teaches that weapon's skill only; bare hands fight at half one's best weapon skill and teach nothing. A <b>warrior</b> follows blades, axes and spears, an <b>archer</b> archery and throwing. Bows, crossbows and pots strike alone in the opening round, and blades, axes and spears reach an archer only once no friend of theirs is left standing in front.</p>
    <p>A fight is fought round by round within the hour, like a tabletop game. In each round every fighter still standing strikes a foe: a d20 plus a third of their level in their weapon's skill must reach the foe's guard, 10 plus half the power of their armour, shield and ward. A 20 always lands and doubles the dice; a 1 always misses. A blow deals the weapon's dice, 2d(2 × its power) (bare hands 1d8), plus half the striker's level in their weapon's skill. A person has 100 health; a creature 5 + 1.5 × its strength.</p>
    <p>Before the first blow the one attacked chooses to fight, flee or yield, with a stance: <b>bold</b> (+2 to hit, −2 guard), <b>careful</b> (−2 to hit, +2 guard) or steady, and what to do with fallen foes if they win: <b>spare</b>, <b>rob</b>, <b>kill</b> or, where their own people keep a gaol, <b>capture</b>: the fallen are held there as for a theft of 100 coins, their bail a ransom to the captors. Where a gaol stands, one who attacks someone who is no enemy and loses is held as for a theft of 60 coins. Once, below half health, a fighter is asked again whether to go on, run or yield; others run at a quarter. Running can be cut off, and a yield is refused when a foe standing means to kill. Others nearby may join either side. After 30 rounds both sides draw off.</p>
    <p>The beaten fall senseless and wake 4 hours later, hurt, unless the winner kills them; death stays rare, and killers are trusted less. A winner who robs takes the goods and the purse, but not the coins in a <b>money belt</b> (60; leatherwork 5) or a <b>smuggler's girdle</b> (250; leatherwork 20, at a tannery) worn under the shirt, unless they find it (30% and 10% of the time); found, it goes with the rest. Hares, goblins and wolves are easy to learn on; a bear is an even fight for a beginner, a troll for a swordsman, a giant needs a veteran or a band.</p>`],
  ["Minions and raids", `
    <p>Minions are raised (skeletons at an ossuary), sworn (oathsworn at a war shrine) or hired (sellswords at an inn). A people keeps at most 3 for each living member, and 1 more for every 4 levels of a member's necromancy. Hired and sworn ones take their keep each dawn (a sellsword 3 coins, an oathsworn 1 bread) from whoever commands them, or else their people's stores, and leave unpaid. They gather, guard home, hold a place (falling on enemies who come, when the fight would go their way, and carrying off goods of the fallen, though never their gear, food or drink) or raid. An order may name which kind of minion it is for.</p>
    <p>A minion gathers only what it has the wits for: a hound hunts; skeletons, bone knights and the colossus dig, quarry, cut wood and forage, but do not farm, fish or keep bees; sellswords, oathsworn and wraiths gather anything.</p>
    <p>A wild wolf or boar (easy), bear (husbandry 4 or so) or ember drake (husbandry 15 or so) may be <b>tamed</b> with bait: 2 raw meat for a wolf, 4 wheat for a boar, 2 honeycomb for a bear, 6 raw meat for a drake. It takes 2 hours and teaches <b>husbandry</b>; the odds are even four levels above what the beast asks. Won over, it is the tamer's minion, taking a minion's room among their people, and eats its keep each dawn (unfed, it leaves); it fights, guards and holds a place but carries nothing, and a wolf also hunts. Failing, the beast takes the bait and mauls the tamer, never to death.</p>
    <p>A raid falls on an enemy settlement, whose walls and watchtowers defend it; ladders and grapnels scale the walls, firepots break them.</p>`],
  ["The dead and necromancy", `
    <p>The undead neither eat, drink nor fall ill, so nothing can be slipped into their food and no fever takes them. A killed one's spirit goes to their people's home, where any of them can call it back (60 bones and 4 grave gold); it rises there at 40 health.</p>
    <p><b>Necromancy</b> raises stronger servants as it grows, at an ossuary: a skeleton (level 1; 3 bones; strength 10), a bone knight (level 3; 6 bones, 2 iron ingots; 18), a wraith (level 6; 4 bones, 2 grave gold, 6 candles; 24) and a bone colossus (level 10; 40 bones, 30 stone, 4 grave gold; 45).</p>
    <p>The dead work <b>rites</b> where they stand: mend bones (level 2; 6 bones) gives their people there 40 health and makes their minions whole; the rite of dread (level 4; 10 bones, 4 candles) makes their minions there fight 50% stronger for a day; the wasting curse (level 8; 8 bones, 1 grave gold) gives every living enemy there a fever.</p>
    <p>A bone shrine lets the dead's minions be sent as far from it as from home. Where a people's bone shrine stands and its minions hold the place, the land is the dead's: the living gather there at 60%, the dead at 125%, until someone breaks the guards.</p>
    <p>The living keep the dead off with <b>hallowed</b> goods: one carried hallows a fight against the dead (the dead's blows need 4 more to land, one's own strike them 4 harder) and is spent by it. Hallowed salt (herbalism 10), hallowed tapers (beekeeping 10), and consecrated grave earth, made by reburying the dead's bones for good (10 bones and a candle, the <b>priest</b>'s devotion; the living only): every bone laid to rest is one the dead cannot raise.</p>
    <p>The grave's own (restless dead, barrow-risen and wights, abbey ghouls, the drowned, forge-wights) never fall on the undead, so the barrows and their grave gold are the dead's to dig; the Barrow King spares nobody.</p>`],
  ["Exploring and relics", `
    <p>Exploring (4h, 3 food for the road) opens hidden roads to unknown places; the chance is 25% + 10% an exploring level, at most 80%. Once a place's hidden roads are known, the country around it holds a few finds by its kind: a shorter road (once a place), a vein that does not grow back, a cache left lying for the taking, or a relic, one of a kind in the valley, told of in tales. Rare finds want a practised explorer: grave gold and star shards exploring 6, a star-iron vein 8, a lord's strongbox 10, the relics 4 to 8.</p>`],
  ["Peoples, councils and creeds", `
    <p>Each people has a home, a sign (sigil), enemies and a way of ruling: a council votes every 7th day at 20:00 on motions (tear down, pay from the treasury, war, peace), or a despot decides alone; a people ruled alone whose ruler is gone follows its first living member by the next day. Some peoples keep a creed that their members are told and live by; the Brotherhood of Thieves' creed forbids robbing a brother, and a brother never gives a brother away.</p>
    <p>One may change sides: at another people's home, if one of them there trusts one enough (trust 3), one forswears one's own people and joins them. The old people hear of it and trust the turncoat much less; a leader who leaves leaves the rule behind, and one's minions stay with the house that raised them.</p>
    <p>When a person dies, kin arrives a day later to take up what they left.</p>
    <p>A player's character has no kin. When one is slain, their spirit waits at <b>the Hollow Altar</b>, a ring of standing stones between Ashford Fields and the Howe, for <b>20 days</b>, and their people are told how much lies there and until when. Anyone standing there may lay coins on the altar for them, a few or many, of any people; once <b>2,500 coins</b> lie there the gods raise them on the spot, hurt but fed, with their skills but without the home and goods they left. Unraised after 20 days, they rise anyway, their people's treasury laying what it can of what is still owed. The risen remember how they died and how long they lay dead. The valley never forgets a player's character: others keep what they felt about them, dead or not.</p>`],
  ["Players and Logos", `
    <p>With an invite code a player brings a group of up to 3 characters (and adds new ones while fewer than 6 live, who may join any people or found the code's second people of its own), whispers to them (once an hour per character; a whisper stays with the character until the next one, which they weigh day and night, saying each night how they stand on it, until their night sets it down as done; they remember the earlier ones and what came of them) and proposes anything to Logos (ten a day per group, up to 1000 characters each). Logos, the world's maker, reads each session and changes one thing: a fix, a new item, craft, building, verb or rule, or a player's proposal. On the Logos tab a change taken from a proposal is marked 📨 with the group's name, and Proposals from players lists every proposal with what Logos said of it after the session it was read.</p>
    <p>After each session the whole history is counted for the viewer (never shown to the characters): a person's page opens with their life, the days lived, all they made, gathered, built, traded, fought, stole and raised, and milestones such as their first building of each kind, first theft, people struck down, feasts and death. Each is named by their highest skill (the Baker, the Thief). Settlements keep their people's history and Stories the valley's: arrivals and deaths, the first of each building, raids that robbed a people, burnings, war and peace, and world events.</p>`],
];

function drawWiki() {
  if (!wiki) {
    $("#wiki").innerHTML = "<p class='muted'>Loading…</p>";
    loadWiki().then(drawWiki);
    return;
  }
  const q = ($("#wiki-q")?.value || "").trim().toLowerCase();
  const keep = (row) => !q || row.join(" ").toLowerCase().replace(/<[^>]+>/g, "").includes(q);
  const items = Object.entries(wiki.items || {}).map(([id, d]) => [`<b>${esc(d.name)}</b>`, esc(d.kind), d.value ?? "", itemEffect(d)]).filter(keep);
  const recipes = Object.entries(wiki.recipes || {}).map(([id, r]) => [
    `<b>${esc(id)}</b>`, wbag(r.inputs), r.creature ? `a ${esc(r.creature)}` : r.feast ? "a feast" : wbag(r.outputs),
    `${esc(r.skill)}${r.min_skill ? ` ${r.min_skill}+` : ""}`, esc(r.station || "anywhere"), `${r.hours}h`,
    [r.species?.length ? `only ${esc(r.species.join(", "))}` : "", r.factions?.length ? `only ${people(r.factions)}` : ""].filter(Boolean).join("; "),
  ]).filter(keep);
  const buildings = Object.entries(wiki.buildings || {}).map(([id, b]) => [
    `<b>${esc(b.name)}</b>`, wbag(b.cost), `${b.work}h`, buildingEffect(b),
    [(b.requires || []).length ? `needs ${esc(b.requires.join(", "))}` : "", b.min_skill ? `building ${b.min_skill}+` : "", b.species?.length ? `only ${esc(b.species.join(", "))}` : "", b.factions?.length ? `only ${people(b.factions)}` : ""].filter(Boolean).join("; "),
    `<span class="muted">${esc(b.note || "")}</span>`,
  ]).filter(keep);
  const creatures = Object.entries(wiki.world?.creatures || {}).map(([id, c]) => [`<b>${esc(c.name)}</b>`, c.strength, wbag(c.upkeep) === "—" ? "none" : `${wbag(c.upkeep)} a day`, c.leash ? `${c.leash}h from home or a shrine` : "anywhere"]).filter(keep);
  const relics = (wiki.explore?.relics || []).map((r) => [`<b>${esc(wname(r.item))}</b>`, esc(r.kinds.join(", ")), esc(r.tale), itemEffect(wiki.items?.[r.item] || {})]).filter(keep);
  const veins = (wiki.explore?.veins || []).map((v) => [`<b>${esc(wname(v.item))}</b>`, v.stock, esc(v.kinds.join(", ")), v.min_skill ? `exploring ${v.min_skill}+` : ""]).filter(keep);
  const factions = Object.entries(state?.factions || {}).map(([fid, f]) => [`${esc(wiki.sigils?.[fid] || f.sigil || "")} <b>${esc(f.name)}</b>`, esc(state.places[f.home]?.name || f.home), esc(f.governance), esc(Object.entries(state.factions).filter(([h, o]) => (f.hostile || []).includes(h) || (o.hostile || []).includes(fid)).map(([, o]) => o.name).join(", ")), esc(wiki.creeds?.[fid]?.text || "")]).filter(keep);
  const trades = Object.entries(wiki.professions || {}).map(([k, d]) => [`<b>${esc(k)}</b>`, esc(d.skills.join(", ")), esc(d.text) + (d.factions?.length ? ` (only ${esc(d.factions.join(", ").replaceAll("_", " "))})` : "")]).filter(keep);
  const rules = RULES.filter(([t, h]) => !q || (t + h).toLowerCase().includes(q));
  $("#wiki").innerHTML = `
    ${rules.map(([t, h]) => `<details class="fold wiki-rule" ${q ? "open" : ""}><summary>${t}</summary>${h}</details>`).join("")}
    <h3>Professions · ${trades.length}</h3>${table(["Profession", "Skills", "Work"], trades)}
    <h3>Peoples</h3>${table(["People", "Home", "Rule", "Enemies", "Creed"], factions)}
    <h3>Buildings · ${buildings.length}</h3>${table(["Building", "Cost", "Work", "What it does", "Needs", ""], buildings)}
    <h3>Recipes · ${recipes.length}</h3>${table(["Recipe", "Takes", "Makes", "Skill", "Where", "Time", ""], recipes)}
    <h3>Items · ${items.length}</h3>${table(["Item", "Kind", "Value", "Use"], items)}
    <h3>Minions</h3>${table(["Kind", "Strength", "Keep", "Reach"], creatures)}
    <h3>Relics</h3>${table(["Relic", "Found in", "Tale", "Use"], relics)}
    <h3>Veins found by exploring</h3>${table(["Vein", "Holds", "Found in", "Needs"], veins)}`;
}
$("#wiki-q").addEventListener("input", () => wiki && drawWiki());
