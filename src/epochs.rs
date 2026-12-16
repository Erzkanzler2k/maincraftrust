// Progression epochs derived from unlocked achievements.

pub struct EpochDef {
    pub name: &'static str,
    pub desc: &'static str,
    /// achievements that must be unlocked to enter this epoch (empty for the first)
    pub reqs: &'static [&'static str],
}

pub const EPOCHS: [EpochDef; 5] = [
    EpochDef { name: "STONE AGE", desc: "Wood, stone and the first tools", reqs: &[] },
    EpochDef { name: "COPPER AGE", desc: "Smelt copper and craft copper tools", reqs: &["copper_age"] },
    EpochDef { name: "IRON AGE", desc: "Smelt iron and gear up", reqs: &["iron_age"] },
    EpochDef { name: "DIAMOND AGE", desc: "Diamonds and obsidian tools", reqs: &["diamonds", "obsidian_tools"] },
    EpochDef { name: "END AGE", desc: "Enter the End and defeat the dragon", reqs: &["the_end", "dragon"] },
];

pub fn current<F: Fn(&str) -> bool>(has: F) -> u8 {
    let mut ep = 0u8;
    for (i, e) in EPOCHS.iter().enumerate().skip(1) {
        if e.reqs.iter().all(|k| has(k)) {
            ep = i as u8;
        } else {
            break;
        }
    }
    ep
}

/// Progress toward the next epoch: (done requirements, total requirements) and the missing key.
pub fn next_progress<F: Fn(&str) -> bool>(current_epoch: u8, has: F) -> Option<(usize, usize, &'static str, &'static str)> {
    let idx = current_epoch as usize + 1;
    let e = EPOCHS.get(idx)?;
    let total = e.reqs.len();
    let done = e.reqs.iter().filter(|k| has(k)).count();
    let missing = e.reqs.iter().find(|k| !has(k)).copied().unwrap_or("");
    Some((done, total, missing, e.name))
}
