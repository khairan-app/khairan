use super::*;
use crate::device_sync::memory::Dice;
use std::collections::{BTreeMap, BTreeSet};

const EPOCH: u32 = 0xe;

fn part(written: u64, first: u64, last: u64, upto: u64) -> Part {
    Part { written, epoch: EPOCH, first, last, upto }
}

fn files(parts: &[Part]) -> Files {
    Files::of(parts.iter().map(|part| (part.to_string(), 10)))
}

fn numbers(way: Option<Vec<Sized>>) -> Option<Vec<u64>> {
    way.map(|way| way.into_iter().map(|(part, _)| part.written).collect())
}

/// The files, by what they are `written`, of the way from `since`.
fn way(parts: &[Part], since: u64) -> Option<Vec<u64>> {
    numbers(files(parts).way(EPOCH, since, &|_| false))
}

#[test]
fn a_name_says_what_the_file_holds() {
    let part = Part { written: 1_798_000_000, epoch: 0x0ab1_2c3d, first: 7, last: 12, upto: 40 };
    let name = "1798000000-0ab12c3d-0000000007-0000000012-0000000040.kdat";
    assert_eq!(part.to_string(), name);
    let device = DeviceId::of_key(b"a key");
    assert_eq!(place_of(device, part), format!("devices/{device}/{name}"));
    assert_eq!(Files::of([(name.to_string(), 10)]).all, [(part, 10)]);
    // On a computer that did not download it.
    assert_eq!(Files::of([(format!("{name}.nextcloud"), 1)]).all, [(part, 1)]);
    assert_eq!(epoch_in_names("0ab12c3d00112233"), Some(0x0ab1_2c3d));
    assert_eq!((epoch_in_names("0ab"), epoch_in_names("epoch of 1")), (None, None));

    let copies = [
        "1798000000-0ab12c3d-0000000007-0000000012-0000000040 (1).kdat",
        "1798000000-0ab12c3d-0000000007-0000000012-0000000040.kdat.tmp",
        "1798000000-0AB12C3D-0000000007-0000000012-0000000040.kdat",
        "1798000000-0ab12c3d-0000000000-0000000012-0000000040.kdat",
        "1798000000-0ab12c3d-0000000013-0000000012-0000000040.kdat",
        "1798000000-0ab12c3d-0000000007-0000000012-0000000011.kdat",
        "1798000000-0ab12c3d-0000000007-0000000012.kdat",
        "1798000000-0ab12c3d-0000000007-0000000012-0000000040-0000000040.kdat",
        "+798000000-0ab12c3d-0000000007-0000000012-0000000040.kdat",
        "179800000é-0ab12c3d-0000000007-0000000012-0000000040.kdat",
    ];
    let found = Files::of(copies.iter().map(|name| (name.to_string(), 10)));
    assert_eq!((found.all.len(), found.strays()), (0, copies.map(String::from).as_slice()));
    // Whoever they are from, they are left alone.
    let others = ["", "~$0123456789abcdef.tmp", ".DS_Store", "Budget.txt"];
    let found = Files::of(others.iter().map(|name| (name.to_string(), 10)));
    assert!(found.all.is_empty() && found.strays().is_empty());
}

#[test]
fn the_way_goes_from_a_place_to_the_last_end() {
    // All at once, in two files, then three changes.
    let parts = [part(1, 1, 500, 700), part(2, 501, 700, 700), part(3, 701, 701, 701), part(4, 702, 703, 703)];
    assert_eq!(way(&parts, 0), Some(vec![1, 2, 3, 4]));
    assert_eq!(way(&parts, 700), Some(vec![3, 4]));
    // From the middle of a file, it is read whole.
    assert_eq!(way(&parts, 600), Some(vec![2, 3, 4]));
    assert_eq!(way(&parts, 703), None);
    assert_eq!(way(&parts, 900), None);
    assert_eq!(way(&[], 0), None);
}

#[test]
fn what_was_not_written_to_its_end_is_not_read() {
    let whole = [part(1, 1, 700, 700)];
    // The second one is still to come: the device was not all said when the first was.
    let cut = [whole[0], part(2, 701, 1_200, 1_900)];
    assert_eq!(way(&cut, 0), Some(vec![1]));
    assert_eq!(way(&cut, 700), None);
    // Nor when the drive brings the end first.
    let end = [whole[0], part(3, 1_201, 1_900, 1_900)];
    assert_eq!(way(&end, 700), None);
    assert_eq!(way(&[cut[1], end[1], whole[0]], 700), Some(vec![2, 3]));
}

#[test]
fn a_file_read_later_than_the_end_is_not_on_its_way() {
    // What had a number up to 700 was written again, and the end of that is missing: an object that was 650 then
    // is now after it, and nobody would know it is missing.
    let parts = [part(1, 1, 700, 700), part(2, 1, 500, 710)];
    assert_eq!(way(&parts, 0), Some(vec![1]));
    assert_eq!(way(&[parts[0], parts[1], part(3, 501, 710, 710)], 0), Some(vec![2, 3]));
}

#[test]
fn of_several_files_the_last_written_is_read() {
    let parts = [part(1, 1, 700, 700), part(2, 701, 701, 701), part(3, 702, 702, 702), part(4, 701, 703, 703)];
    assert_eq!(way(&parts, 0), Some(vec![1, 4]));
    assert_eq!(way(&parts, 701), Some(vec![4]));
    // One that does not open is done without, when the others allow it.
    let without = |shut: u64| numbers(files(&parts).way(EPOCH, 0, &|part| part.written == shut));
    assert_eq!(without(4), Some(vec![1, 2, 3]));
    assert_eq!(without(1), None);
}

#[test]
fn the_last_numbering_that_is_whole_is_read() {
    let of = |epoch: u32, part: Part| Part { epoch, ..part };
    let old = [of(1, part(1, 1, 700, 700)), of(1, part(2, 701, 702, 702))];
    let started = of(2, part(3, 1, 500, 600));
    let news = |parts: &[Part], at: Option<(u32, u64)>| numbers(files(parts).news(at, &|_| false));
    let parts = [old[0], old[1], started];
    assert_eq!(news(&parts, None), Some(vec![1, 2]));
    assert_eq!(news(&parts, Some((1, 700))), Some(vec![2]));
    assert_eq!(news(&parts, Some((1, 702))), None);
    let parts = [old[0], old[1], started, of(2, part(4, 501, 600, 600))];
    for at in [None, Some((1, 702)), Some((3, 9))] {
        assert_eq!(news(&parts, at), Some(vec![3, 4]), "{at:?}");
    }
    // Read already, the former one is not looked at.
    assert_eq!(news(&parts, Some((2, 600))), None);
}

#[test]
fn a_run_is_what_was_said_at_once() {
    let parts = [part(1, 1, 500, 700), part(2, 501, 700, 700), part(3, 701, 701, 701)];
    let way = files(&parts).way(EPOCH, 0, &|_| false).unwrap();
    assert_eq!(runs(&way), [Run { after: 0, size: 20 }, Run { after: 700, size: 10 }]);
    assert!(runs(&[]).is_empty());
}

/// The objects a device knows: the number and the version of each.
type Known = BTreeMap<u64, (u64, u64)>;

/// A device whose objects change while it writes them, and its files.
struct Model {
    dice: Dice,
    /// What it knew when its numbering had reached each number.
    then: Vec<Known>,
    files: BTreeMap<Part, Known>,
    written: u64,
}

impl Model {
    fn now(&self) -> &Known {
        self.then.last().unwrap()
    }

    fn seq(&self) -> u64 {
        self.then.len() as u64 - 1
    }

    fn change(&mut self) {
        let mut now = self.now().clone();
        let version = now.values().map(|(_, version)| version).max().unwrap_or(&0) + 1;
        now.insert(self.dice.below(12), (self.seq() + 1, version));
        self.then.push(now);
    }

    /// Writes what has a number after `since`, a few objects in each file, others changing meanwhile. Left there,
    /// now and then.
    fn write(&mut self, since: u64) {
        let mut at = since;
        loop {
            let mut held: Vec<(u64, (u64, u64))> = self.now().iter().filter(|(_, (n, _))| *n > at).map(|(o, k)| (*o, *k)).collect();
            held.sort_by_key(|(_, (n, _))| *n);
            let more = held.len() > 4;
            held.truncate(4);
            let last = if more { held.last().unwrap().1.0 } else { self.seq() };
            if last == at {
                return;
            }
            self.written += 1;
            self.files.insert(part(self.written, at + 1, last, self.seq()), held.into_iter().collect());
            at = last;
            if !more || self.dice.one_in(12) {
                return;
            }
            for _ in 0..self.dice.below(3) {
                self.change();
            }
        }
    }
}

/// Whatever the order, the files that are missing and what changed while they were written: the files of a way say
/// what the device knew at one moment, all of it, and nothing of what came after.
#[test]
fn a_way_tells_of_one_moment() {
    let (mut read, mut whole) = (0, 0);
    for seed in 0..3_000 {
        let mut device = Model { dice: Dice(seed), then: vec![Known::new()], files: BTreeMap::new(), written: 0 };
        for _ in 0..device.dice.below(40) {
            match device.dice.below(8) {
                0..=3 => device.change(),
                // From where the last file ends, or from before.
                4..=6 => {
                    let end = device.files.keys().map(|part| part.last).max().unwrap_or(0);
                    let since = if device.dice.one_in(3) { device.dice.below(end + 1) } else { end };
                    device.write(since);
                }
                _ => {
                    let parts: Vec<Part> = device.files.keys().copied().collect();
                    let gone = device.dice.pick(&parts);
                    gone.map(|gone| device.files.remove(&gone));
                }
            }
        }
        let parts: Vec<Part> = device.files.keys().copied().collect();
        for since in 0..=device.seq() {
            // Every number of the way to `end`, whatever the files that hold it.
            let reaches = |end: u64| {
                let mut there: BTreeSet<u64> = BTreeSet::new();
                parts.iter().filter(|p| p.upto <= end).for_each(|p| there.extend(p.first..=p.last));
                (since + 1..=end).all(|n| there.contains(&n))
            };
            let ends = parts.iter().filter(|p| p.is_end() && p.last > since).map(|p| p.last);
            let furthest = ends.filter(|end| reaches(*end)).max();
            let found = files(&parts).way(EPOCH, since, &|_| false);
            assert_eq!(found.as_ref().map(|way| way.last().unwrap().0.last), furthest, "{seed}: {parts:?}");
            let (Some(way), Some(end)) = (found, furthest) else { continue };
            read += 1;
            whole += usize::from(end == device.seq());
            let mut said = Known::new();
            for (part, _) in way {
                said.extend(device.files[&part].iter().map(|(o, k)| (*o, *k)));
            }
            let then = &device.then[usize::try_from(end).unwrap()];
            assert!(said.iter().all(|(o, k)| then[o] == *k), "{seed}: from {since} to {end}, {said:?} instead of {then:?}");
            let missing: Vec<_> = then.iter().filter(|(o, (n, _))| *n > since && !said.contains_key(o)).collect();
            assert!(missing.is_empty(), "{seed}: from {since} to {end}, without {missing:?}");
        }
    }
    assert!(read > 10_000 && whole > 1_000, "{read} ways, {whole} to the last change");
}
