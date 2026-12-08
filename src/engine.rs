//! Mesin Monopoli — port Rust dari monopoly.py (aturan identik).
use rand::seq::SliceRandom;
use rand::Rng;
use serde_json::{json, Value};
use std::collections::HashMap;

pub const START_CASH: i64 = 1500;
pub const GO_SALARY: i64 = 200;
pub const JAIL_FINE: i64 = 50;
pub const MAX_PLAYERS: usize = 4;
const HOUSE_MULT: [i64; 6] = [1, 5, 12, 30, 65, 90];

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Go,
    Property,
    Chest,
    Chance,
    Tax,
    Railroad,
    Utility,
    JailVisit,
    Parking,
    GoToJail,
}

#[derive(Clone)]
pub struct Tile {
    pub kind: Kind,
    pub name: &'static str,
    pub group: Option<&'static str>,
    pub price: Option<i64>,
    pub rent: Option<i64>,
    pub amount: Option<i64>,
}

fn prop(name: &'static str, group: &'static str, price: i64) -> Tile {
    Tile {
        kind: Kind::Property,
        name,
        group: Some(group),
        price: Some(price),
        rent: Some((price / 10).max(2)),
        amount: None,
    }
}
fn rail(name: &'static str) -> Tile {
    Tile { kind: Kind::Railroad, name, group: None, price: Some(200), rent: None, amount: None }
}
fn util(name: &'static str) -> Tile {
    Tile { kind: Kind::Utility, name, group: None, price: Some(150), rent: None, amount: None }
}
fn plain(kind: Kind, name: &'static str) -> Tile {
    Tile { kind, name, group: None, price: None, rent: None, amount: None }
}
fn tax(name: &'static str, amount: i64) -> Tile {
    Tile { kind: Kind::Tax, name, group: None, price: None, rent: None, amount: Some(amount) }
}

pub fn tiles() -> Vec<Tile> {
    vec![
        plain(Kind::Go, "MULAI"),
        prop("Kota Tua", "coklat", 60),
        plain(Kind::Chest, "Dana Umum"),
        prop("Monas", "coklat", 60),
        tax("Pajak Penghasilan", 200),
        rail("Stasiun Gambir"),
        prop("Ancol", "birumuda", 100),
        plain(Kind::Chance, "Kesempatan"),
        prop("Ragunan", "birumuda", 100),
        prop("TMII", "birumuda", 120),
        plain(Kind::JailVisit, "Penjara / Lewat"),
        prop("Bandung", "pink", 140),
        util("PLN"),
        prop("Bogor", "pink", 140),
        prop("Depok", "pink", 160),
        rail("Stasiun Bandung"),
        prop("Semarang", "oranye", 180),
        plain(Kind::Chest, "Dana Umum"),
        prop("Solo", "oranye", 180),
        prop("Yogyakarta", "oranye", 200),
        plain(Kind::Parking, "Parkir Bebas"),
        prop("Surabaya", "merah", 220),
        plain(Kind::Chance, "Kesempatan"),
        prop("Malang", "merah", 220),
        prop("Kediri", "merah", 240),
        rail("Stasiun Tugu"),
        prop("Medan", "kuning", 260),
        prop("Palembang", "kuning", 260),
        util("PDAM"),
        prop("Batam", "kuning", 280),
        plain(Kind::GoToJail, "Masuk Penjara"),
        prop("Makassar", "hijau", 300),
        prop("Manado", "hijau", 300),
        plain(Kind::Chest, "Dana Umum"),
        prop("Balikpapan", "hijau", 320),
        rail("Stasiun Gubeng"),
        plain(Kind::Chance, "Kesempatan"),
        prop("Bali", "birutua", 350),
        tax("Pajak Barang Mewah", 100),
        prop("Jakarta", "birutua", 400),
    ]
}

pub const GROUP_ORDER: [&str; 8] = [
    "coklat", "birumuda", "pink", "oranye", "merah", "kuning", "hijau", "birutua",
];
pub fn group_color(group: &str) -> &'static str {
    match group {
        "coklat" => "#7b4a2b",
        "birumuda" => "#aee2ff",
        "pink" => "#d93a96",
        "oranye" => "#f7922e",
        "merah" => "#e03131",
        "kuning" => "#f2c230",
        "hijau" => "#2f9e44",
        "birutua" => "#1c4fa0",
        _ => "#999999",
    }
}
fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Go => "go",
        Kind::Property => "property",
        Kind::Chest => "chest",
        Kind::Chance => "chance",
        Kind::Tax => "tax",
        Kind::Railroad => "railroad",
        Kind::Utility => "utility",
        Kind::JailVisit => "jail_visit",
        Kind::Parking => "parking",
        Kind::GoToJail => "goto_jail",
    }
}
pub fn group_tiles() -> HashMap<&'static str, Vec<usize>> {
    let mut map: HashMap<&'static str, Vec<usize>> = HashMap::new();
    for (i, t) in tiles().iter().enumerate() {
        if t.kind == Kind::Property {
            map.entry(t.group.unwrap()).or_default().push(i);
        }
    }
    map
}
fn railroads() -> Vec<usize> {
    tiles().iter().enumerate().filter(|(_, t)| t.kind == Kind::Railroad).map(|(i, _)| i).collect()
}
fn utilities() -> Vec<usize> {
    tiles().iter().enumerate().filter(|(_, t)| t.kind == Kind::Utility).map(|(i, _)| i).collect()
}
pub fn house_cost(tile: usize) -> i64 {
    let group = tiles()[tile].group.unwrap_or("");
    let idx = GROUP_ORDER.iter().position(|g| *g == group).unwrap_or(0) as i64;
    50 * (1 + idx / 2)
}

#[derive(Clone)]
pub struct Card {
    pub text: &'static str,
    pub money: Option<i64>,
    pub move_to: Option<usize>,
    pub jail: bool,
    pub collect_each: Option<i64>,
    pub pay_each: Option<i64>,
}
fn card(text: &'static str) -> Card {
    Card { text, money: None, move_to: None, jail: false, collect_each: None, pay_each: None }
}
fn chance_deck() -> Vec<Card> {
    let mut v = vec![
        Card { move_to: Some(0), ..card("Maju ke MULAI, ambil $200.") },
        Card { money: Some(50), ..card("Dividen bank: terima $50.") },
        Card { money: Some(-15), ..card("Denda tilang: bayar $15.") },
        Card { move_to: Some(37), ..card("Maju ke Bali.") },
        Card { jail: true, ..card("Masuk penjara!") },
        Card { collect_each: Some(50), ..card("Kursi ketua: terima $50 dari tiap pemain.") },
        Card { money: Some(100), ..card("Investasi panen: terima $100.") },
        Card { money: Some(-40), ..card("Perbaikan rumah: bayar $40.") },
        Card { move_to: Some(5), ..card("Maju ke Stasiun Gambir.") },
        Card { money: Some(30), ..card("Ulang tahun: terima $30.") },
    ];
    v.reverse();
    v
}
fn chest_deck() -> Vec<Card> {
    let mut v = vec![
        Card { money: Some(100), ..card("Tabungan jatuh tempo: terima $100.") },
        Card { money: Some(-50), ..card("Biaya dokter: bayar $50.") },
        Card { money: Some(25), ..card("Menang lomba: terima $25.") },
        Card { move_to: Some(0), ..card("Maju ke MULAI, ambil $200.") },
        Card { jail: true, ..card("Masuk penjara!") },
        Card { money: Some(100), ..card("Warisan keluarga: terima $100.") },
        Card { pay_each: Some(40), ..card("Iuran warga: bayar $40 dari kantongmu ke tiap pemain.") },
        Card { money: Some(20), ..card("Pengembalian pajak: terima $20.") },
    ];
    v.reverse();
    v
}

#[derive(Clone)]
pub struct Game {
    pub host: String,
    pub players: Vec<String>,
    pub phase: String,
    pub cash: HashMap<String, i64>,
    pub pos: HashMap<String, usize>,
    pub jailed: HashMap<String, bool>,
    pub jail_tries: HashMap<String, i64>,
    pub bankrupt: Vec<String>,
    pub owners: HashMap<String, String>,
    pub houses: HashMap<String, i64>,
    pub turn: usize,
    pub dice: Vec<i64>,
    pub doubles: i64,
    pub pending: Option<usize>,
    pub winner: Option<String>,
    pub log: Vec<String>,
    pub card: Option<String>,
    pub chance: Vec<Card>,
    pub chest: Vec<Card>,
    pub roll_again: bool,
}

impl Game {
    pub fn new(host: &str) -> Self {
        Game {
            host: host.to_string(),
            players: vec![],
            phase: "lobby".into(),
            cash: HashMap::new(),
            pos: HashMap::new(),
            jailed: HashMap::new(),
            jail_tries: HashMap::new(),
            bankrupt: vec![],
            owners: HashMap::new(),
            houses: HashMap::new(),
            turn: 0,
            dice: vec![],
            doubles: 0,
            pending: None,
            winner: None,
            log: vec![],
            card: None,
            chance: vec![],
            chest: vec![],
            roll_again: false,
        }
    }
    fn log(&mut self, text: String) {
        self.log.push(text);
        let excess = self.log.len().saturating_sub(30);
        if excess > 0 {
            self.log.drain(0..excess);
        }
    }
    fn active(&self) -> Vec<String> {
        self.players.iter().filter(|p| !self.bankrupt.contains(p)).cloned().collect()
    }
    fn owns_group(&self, user: &str, group: &str) -> bool {
        group_tiles()[group]
            .iter()
            .all(|i| self.owners.get(&i.to_string()).map(|o| o == user).unwrap_or(false))
    }
    pub fn rent_due(&self, tile: usize, dice_total: i64) -> i64 {
        let t = &tiles()[tile];
        let owner = match self.owners.get(&tile.to_string()) {
            Some(o) => o.clone(),
            None => return 0,
        };
        match t.kind {
            Kind::Property => {
                let houses = *self.houses.get(&tile.to_string()).unwrap_or(&0);
                let base = t.rent.unwrap_or(0);
                if houses > 0 {
                    base * HOUSE_MULT[houses as usize]
                } else if self.owns_group(&owner, t.group.unwrap()) {
                    base * 2
                } else {
                    base
                }
            }
            Kind::Railroad => {
                let count = railroads()
                    .iter()
                    .filter(|i| self.owners.get(&i.to_string()).map(|o| *o == owner).unwrap_or(false))
                    .count() as i64;
                25 * 2i64.pow((count - 1).max(0) as u32)
            }
            Kind::Utility => {
                let count = utilities()
                    .iter()
                    .filter(|i| self.owners.get(&i.to_string()).map(|o| *o == owner).unwrap_or(false))
                    .count();
                dice_total * if count == 2 { 10 } else { 4 }
            }
            _ => 0,
        }
    }
    fn pay(&mut self, user: &str, amount: i64, creditor: Option<&str>) -> bool {
        if amount <= 0 {
            return true;
        }
        let cash = *self.cash.get(user).unwrap_or(&0);
        if cash >= amount {
            self.cash.insert(user.to_string(), cash - amount);
            if let Some(c) = creditor {
                *self.cash.entry(c.to_string()).or_insert(0) += amount;
            }
            return true;
        }
        if let Some(c) = creditor {
            *self.cash.entry(c.to_string()).or_insert(0) += cash;
        }
        self.cash.insert(user.to_string(), 0);
        self.bankrupt(user);
        false
    }
    fn bankrupt(&mut self, user: &str) {
        if self.bankrupt.contains(&user.to_string()) {
            return;
        }
        self.bankrupt.push(user.to_string());
        let owned: Vec<String> = self
            .owners
            .iter()
            .filter(|(_, v)| *v == user)
            .map(|(k, _)| k.clone())
            .collect();
        for tile in owned {
            self.owners.remove(&tile);
            self.houses.remove(&tile);
        }
        self.jailed.insert(user.to_string(), false);
        self.log(format!("💸 {} bangkrut dan keluar dari permainan.", user));
        let aktif = self.active();
        if aktif.len() == 1 && self.phase != "lobby" {
            self.phase = "finished".into();
            self.winner = Some(aktif[0].clone());
            self.log(format!("🏆 {} memenangkan Monopoli!", aktif[0]));
        }
    }
    fn send_jail(&mut self, user: &str) {
        self.pos.insert(user.to_string(), 10);
        self.jailed.insert(user.to_string(), true);
        self.jail_tries.insert(user.to_string(), 0);
        self.pending = None;
        self.log(format!("🚔 {} masuk penjara.", user));
    }
    fn move_steps(&mut self, user: &str, steps: usize) -> usize {
        let old = *self.pos.get(user).unwrap_or(&0);
        let new = (old + steps) % 40;
        if new < old {
            *self.cash.entry(user.to_string()).or_insert(0) += GO_SALARY;
            self.log(format!("{} melewati MULAI: +${}.", user, GO_SALARY));
        }
        self.pos.insert(user.to_string(), new);
        new
    }
    fn draw(&mut self, kind: &str, rng: &mut impl Rng) -> Card {
        if kind == "chance" {
            if self.chance.is_empty() {
                let mut deck = chance_deck();
                deck.shuffle(rng);
                self.chance = deck;
            }
            self.chance.pop().unwrap()
        } else {
            if self.chest.is_empty() {
                let mut deck = chest_deck();
                deck.shuffle(rng);
                self.chest = deck;
            }
            self.chest.pop().unwrap()
        }
    }
    fn apply_card(&mut self, user: &str, card: &Card, rng: &mut impl Rng, depth: i32) {
        self.card = Some(card.text.to_string());
        self.log(format!("🃏 {}: {}", user, card.text));
        if card.jail {
            self.send_jail(user);
            return;
        }
        if let Some(money) = card.money {
            if money >= 0 {
                *self.cash.entry(user.to_string()).or_insert(0) += money;
            } else {
                self.pay(user, -money, None);
            }
            return;
        }
        if let Some(each) = card.collect_each {
            let others: Vec<String> = self.active().into_iter().filter(|p| p != user).collect();
            for other in others {
                self.pay(&other, each, Some(user));
            }
            return;
        }
        if let Some(each) = card.pay_each {
            let others: Vec<String> = self.active().into_iter().filter(|p| p != user).collect();
            for other in others {
                if self.bankrupt.contains(&user.to_string()) {
                    break;
                }
                self.pay(user, each, Some(&other));
            }
            return;
        }
        if let Some(target) = card.move_to {
            let cur = *self.pos.get(user).unwrap_or(&0);
            let steps = (target + 40 - cur) % 40;
            let pos = self.move_steps(user, steps);
            if depth == 0 {
                self.resolve_landing(user, pos, rng, 1);
            }
        }
    }
    fn resolve_landing(&mut self, user: &str, pos: usize, rng: &mut impl Rng, depth: i32) {
        let t = tiles()[pos].clone();
        self.pending = None;
        match t.kind {
            Kind::Property | Kind::Railroad | Kind::Utility => {
                let owner = self.owners.get(&pos.to_string()).cloned();
                match owner {
                    None => {
                        if *self.cash.get(user).unwrap_or(&0) >= t.price.unwrap_or(0) {
                            self.pending = Some(pos);
                            self.phase = "decide".into();
                        } else {
                            self.phase = "end".into();
                        }
                    }
                    Some(owner) => {
                        if owner != user {
                            let total: i64 = self.dice.iter().sum();
                            let due = self.rent_due(pos, if total == 0 { 7 } else { total });
                            self.log(format!(
                                "{} membayar sewa ${} ke {} ({}).",
                                user, due, owner, t.name
                            ));
                            self.pay(user, due, Some(&owner));
                        }
                        if self.phase != "finished" {
                            self.phase = "end".into();
                        }
                    }
                }
            }
            Kind::Tax => {
                let amount = t.amount.unwrap_or(0);
                self.log(format!("{} membayar {} ${}.", user, t.name, amount));
                self.pay(user, amount, None);
                if self.phase != "finished" {
                    self.phase = "end".into();
                }
            }
            Kind::Chance | Kind::Chest => {
                if depth == 0 {
                    let kind = if t.kind == Kind::Chance { "chance" } else { "chest" };
                    let card = self.draw(kind, rng);
                    self.apply_card(user, &card, rng, 0);
                    if self.phase != "finished" && !self.jailed.get(user).copied().unwrap_or(false) {
                        self.phase = if self.pending.is_none() { "end".into() } else { "decide".into() };
                    }
                } else {
                    self.phase = "end".into();
                }
            }
            Kind::GoToJail => {
                self.send_jail(user);
                self.phase = "end".into();
            }
            _ => {
                self.phase = "end".into();
            }
        }
    }
    fn current(&self) -> Option<String> {
        if self.players.is_empty() {
            None
        } else {
            Some(self.players[self.turn % self.players.len()].clone())
        }
    }
    fn advance(&mut self) {
        let n = self.players.len();
        for step in 1..=n {
            let nxt = (self.turn + step) % n;
            if !self.bankrupt.contains(&self.players[nxt]) {
                self.turn = nxt;
                break;
            }
        }
        self.doubles = 0;
        self.pending = None;
        self.card = None;
        self.roll_again = false;
        if self.phase != "finished" {
            self.phase = "roll".into();
        }
    }
    fn do_roll(&mut self, user: &str, rng: &mut impl Rng) {
        if self.jailed.get(user).copied().unwrap_or(false) {
            self.dice = vec![rng.gen_range(1..=6), rng.gen_range(1..=6)];
            let (a, b) = (self.dice[0], self.dice[1]);
            self.log(format!("🎲 {} (penjara) melempar {}+{}.", user, a, b));
            if a == b {
                self.jailed.insert(user.to_string(), false);
                self.jail_tries.insert(user.to_string(), 0);
                self.log(format!("{} dapat kembar — bebas dari penjara!", user));
                let pos = self.move_steps(user, (a + b) as usize);
                self.resolve_landing(user, pos, rng, 0);
                if self.phase != "finished" {
                    self.phase = if self.pending.is_none() { "end".into() } else { "decide".into() };
                }
                return;
            }
            let tries = self.jail_tries.get(user).copied().unwrap_or(0) + 1;
            self.jail_tries.insert(user.to_string(), tries);
            if tries >= 3 {
                self.log(format!("{} gagal 3x — wajib bayar denda ${}.", user, JAIL_FINE));
                if self.pay(user, JAIL_FINE, None) {
                    self.jailed.insert(user.to_string(), false);
                    let pos = self.move_steps(user, (a + b) as usize);
                    self.resolve_landing(user, pos, rng, 0);
                    if self.phase != "finished" {
                        self.phase = if self.pending.is_none() { "end".into() } else { "decide".into() };
                    }
                } else {
                    self.phase = "end".into();
                }
            } else {
                self.phase = "end".into();
            }
            return;
        }
        self.dice = vec![rng.gen_range(1..=6), rng.gen_range(1..=6)];
        let (a, b) = (self.dice[0], self.dice[1]);
        self.log(format!("🎲 {} melempar {}+{}.", user, a, b));
        if a == b {
            self.doubles += 1;
            if self.doubles >= 3 {
                self.log(format!("{} kembar 3x berturut — masuk penjara!", user));
                self.send_jail(user);
                self.phase = "end".into();
                return;
            }
        } else {
            self.doubles = 0;
        }
        let pos = self.move_steps(user, (a + b) as usize);
        self.resolve_landing(user, pos, rng, 0);
        if self.phase == "finished" || self.bankrupt.contains(&user.to_string()) {
            return;
        }
        if self.jailed.get(user).copied().unwrap_or(false) {
            self.phase = "end".into();
            return;
        }
        if a == b && self.phase == "end" {
            self.log(format!("{} dapat kembar — lempar lagi!", user));
            self.phase = "roll".into();
        } else if a == b && self.phase == "decide" {
            self.roll_again = true;
        }
    }

    pub fn action(
        &mut self,
        user: &str,
        action: &str,
        data: &Value,
        rng: &mut impl Rng,
    ) -> Option<String> {
        let phase = self.phase.clone();
        match action {
            "join" => {
                if self.players.contains(&user.to_string()) {
                    return None;
                }
                if self.players.is_empty() {
                    self.host = user.to_string();
                }
                if phase != "lobby" {
                    return Some("Permainan sudah berjalan.".into());
                }
                if self.players.len() >= MAX_PLAYERS {
                    return Some("Meja monopoli penuh (4 pemain).".into());
                }
                self.players.push(user.to_string());
                self.cash.insert(user.to_string(), START_CASH);
                self.pos.insert(user.to_string(), 0);
                self.jailed.insert(user.to_string(), false);
                self.jail_tries.insert(user.to_string(), 0);
                self.log(format!("{} bergabung di meja monopoli.", user));
                return None;
            }
            "leave" => {
                if !self.players.contains(&user.to_string()) {
                    return None;
                }
                if phase == "lobby" {
                    self.players.retain(|p| p != user);
                    self.cash.remove(user);
                    self.pos.remove(user);
                    if self.host == user {
                        if let Some(first) = self.players.first() {
                            self.host = first.clone();
                        }
                    }
                    return None;
                }
                if phase != "finished" {
                    let was_turn = self.current().map(|c| c == user).unwrap_or(false);
                    self.pay(user, 1_000_000_000, None);
                    if was_turn && self.phase != "finished" {
                        self.advance();
                    }
                }
                return None;
            }
            "start" => {
                if user != self.host {
                    return Some("Hanya host yang bisa memulai.".into());
                }
                if phase != "lobby" {
                    return Some("Permainan sudah berjalan.".into());
                }
                if self.players.len() < 2 {
                    return Some("Monopoli butuh minimal 2 pemain.".into());
                }
                self.phase = "roll".into();
                self.turn = 0;
                self.log("🏁 Monopoli dimulai! Semua pemain mulai dengan $1.500.".into());
                return None;
            }
            _ => {}
        }
        if phase == "lobby" || phase == "finished" {
            return Some("Permainan belum berjalan.".into());
        }
        if self.current().map(|c| c != user).unwrap_or(true) {
            return Some("Belum giliranmu.".into());
        }
        if self.bankrupt.contains(&user.to_string()) {
            return Some("Kamu sudah bangkrut.".into());
        }
        match action {
            "roll" => {
                if phase != "roll" {
                    return Some("Tidak bisa melempar sekarang.".into());
                }
                self.do_roll(user, rng);
                None
            }
            "jail_pay" => {
                if !self.jailed.get(user).copied().unwrap_or(false) {
                    return Some("Kamu tidak di penjara.".into());
                }
                if phase != "roll" {
                    return Some("Bayar denda di awal giliranmu.".into());
                }
                if !self.pay(user, JAIL_FINE, None) {
                    return None;
                }
                self.jailed.insert(user.to_string(), false);
                self.jail_tries.insert(user.to_string(), 0);
                self.log(format!("{} membayar denda ${} dan bebas.", user, JAIL_FINE));
                None
            }
            "buy" => {
                if phase != "decide" || self.pending.is_none() {
                    return Some("Tidak ada properti yang ditawarkan.".into());
                }
                let tile = self.pending.unwrap();
                let price = tiles()[tile].price.unwrap_or(0);
                if *self.cash.get(user).unwrap_or(&0) < price {
                    return Some("Uangmu tidak cukup.".into());
                }
                *self.cash.entry(user.to_string()).or_insert(0) -= price;
                self.owners.insert(tile.to_string(), user.to_string());
                self.pending = None;
                self.phase = if self.roll_again { "roll".into() } else { "end".into() };
                self.roll_again = false;
                let name = tiles()[tile].name;
                self.log(format!("🏠 {} membeli {} seharga ${}.", user, name, price));
                None
            }
            "pass" => {
                if phase != "decide" || self.pending.is_none() {
                    return Some("Tidak ada yang perlu dilewati.".into());
                }
                let tile = self.pending.unwrap();
                let name = tiles()[tile].name;
                self.log(format!("{} melewatkan {}.", user, name));
                self.pending = None;
                self.phase = if self.roll_again { "roll".into() } else { "end".into() };
                self.roll_again = false;
                None
            }
            "build" => {
                let tile = data.get("tile").and_then(|v| v.as_u64()).map(|v| v as usize);
                let tile = match tile {
                    Some(t) if t < 40 => t,
                    _ => return Some("Petak tidak valid.".into()),
                };
                let t = tiles()[tile].clone();
                if t.kind != Kind::Property
                    || self.owners.get(&tile.to_string()).map(|o| o != user).unwrap_or(true)
                {
                    return Some("Itu bukan propertimu.".into());
                }
                if !self.owns_group(user, t.group.unwrap()) {
                    return Some("Bangun rumah hanya bila punya satu grup warna penuh.".into());
                }
                let houses = *self.houses.get(&tile.to_string()).unwrap_or(&0);
                if houses >= 5 {
                    return Some("Sudah ada hotel di petak ini.".into());
                }
                let cost = house_cost(tile);
                if *self.cash.get(user).unwrap_or(&0) < cost {
                    return Some("Uangmu tidak cukup untuk membangun.".into());
                }
                *self.cash.entry(user.to_string()).or_insert(0) -= cost;
                self.houses.insert(tile.to_string(), houses + 1);
                let label = if houses + 1 == 5 { "hotel" } else { "rumah" };
                self.log(format!("🔨 {} membangun {} di {} (${}).", user, label, t.name, cost));
                None
            }
            "end_turn" => {
                if phase == "decide" {
                    return Some("Putuskan dulu: beli atau lewati properti ini.".into());
                }
                if phase == "roll" {
                    return Some("Lempar dadu dulu.".into());
                }
                self.advance();
                None
            }
            _ => Some("Aksi monopoli tidak dikenal.".into()),
        }
    }

    pub fn view(&self, user: &str) -> Value {
        let all_tiles = tiles();
        let mut players = Vec::new();
        for name in &self.players {
            let owned: Vec<usize> = self
                .owners
                .iter()
                .filter(|(_, v)| *v == name)
                .map(|(k, _)| k.parse().unwrap_or(0))
                .collect();
            let mut worth = *self.cash.get(name).unwrap_or(&0);
            worth += owned.iter().map(|i| all_tiles[*i].price.unwrap_or(0)).sum::<i64>();
            worth += owned
                .iter()
                .filter(|i| all_tiles[**i].kind == Kind::Property)
                .map(|i| self.houses.get(&i.to_string()).copied().unwrap_or(0) * house_cost(*i))
                .sum::<i64>();
            players.push(json!({
                "name": name,
                "cash": self.cash.get(name).copied().unwrap_or(0),
                "pos": self.pos.get(name).copied().unwrap_or(0),
                "jailed": self.jailed.get(name).copied().unwrap_or(false),
                "bankrupt": self.bankrupt.contains(name),
                "properties": owned,
                "worth": worth,
            }));
        }
        let pending_tile = self.pending.map(|p| {
            let t = &all_tiles[p];
            json!({"index": p, "name": t.name, "price": t.price.unwrap_or(0), "type": kind_name(t.kind)})
        });
        let tiles_meta: Vec<Value> = all_tiles
            .iter()
            .map(|t| {
                let mut m = json!({"type": kind_name(t.kind), "name": t.name});
                if let Some(price) = t.price {
                    m["price"] = json!(price);
                }
                if t.kind == Kind::Property {
                    m["group"] = json!(t.group.unwrap());
                    m["color"] = json!(group_color(t.group.unwrap()));
                }
                m
            })
            .collect();
        let mut house_costs = serde_json::Map::new();
        for group in group_tiles().values() {
            for i in group {
                house_costs.insert(i.to_string(), json!(house_cost(*i)));
            }
        }
        let recent: Vec<String> = self.log.iter().rev().take(10).rev().cloned().collect();
        json!({
            "type": "monopoly_state",
            "host": self.host,
            "phase": self.phase,
            "players": players,
            "current": self.current(),
            "you": user,
            "owners": self.owners,
            "houses": self.houses,
            "dice": self.dice,
            "pending": self.pending,
            "pending_tile": pending_tile,
            "winner": self.winner,
            "card": self.card,
            "log": recent,
            "tiles": tiles_meta,
            "house_costs": house_costs,
        })
    }
}
