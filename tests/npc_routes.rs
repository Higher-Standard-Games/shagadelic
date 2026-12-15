//! Finding ways over a floor, through public APIs only.

use shagadelic::npc::{Grid, Point, Routes, Search, distance, without_loops};

/// Two rooms side by side, 10 m by 4 m each, with a wall at z = 4 that has a
/// gap at x = 8 to 9, and a flight of stairs at x = 0 to -3 up to 2.4 m.
fn floor([x, y, z]: Point) -> Option<f32> {
    if (-3.0..0.0).contains(&x) && (0.0..1.0).contains(&z) {
        return Some((-x / 0.3).ceil() * 0.2);
    }
    if (-8.0..-3.0).contains(&x) && (0.0..4.0).contains(&z) && y > 1.5 {
        return Some(2.2);
    }
    let wall = (3.8..4.2).contains(&z) && !(8.0..9.0).contains(&x);
    ((0.0..10.0).contains(&x) && (0.0..8.0).contains(&z) && !wall).then_some(0.0)
}

fn walkable(points: impl IntoIterator<Item = Point>) {
    let points: Vec<Point> = points.into_iter().collect();
    for pair in points.windows(2) {
        assert!(distance(pair[0], pair[1]) < 0.5, "{pair:?} is a leap");
        assert!(floor(pair[0]).is_some(), "{pair:?} is in a wall");
    }
}

#[test]
fn a_way_leads_through_the_gap_and_up_the_stairs() {
    let mut routes = Routes::new([1.0, 0.0, 6.0], Grid::default());
    let from = [1.0, 0.0, 1.0];
    let way = routes.find(from, 1, &mut floor).unwrap();
    assert!(way.points.iter().any(|at| (8.0..9.0).contains(&at[0])));
    assert!((15.0..19.0).contains(&way.length), "{} m", way.length);
    assert_eq!(way.points.back(), Some(&[1.0, 0.0, 6.0]));
    walkable(way.points);

    let mut upstairs = Routes::new([-6.0, 2.2, 3.0], Grid::default());
    let way = upstairs.find(from, 1, &mut floor).unwrap();
    assert!(way.points.iter().any(|at| (1.0..1.8).contains(&at[1])));
    walkable(way.points);
}

#[test]
fn nowhere_to_go_ends_the_search() {
    let mut routes = Routes::new([20.0, 0.0, 20.0], Grid::default());
    assert_eq!(routes.find([1.0, 0.0, 1.0], 1, &mut floor), None);
    let grid = Grid {
        furthest: 5.0,
        ..Grid::default()
    };
    let mut short = Routes::new([1.0, 0.0, 6.0], grid);
    assert_eq!(short.find([1.0, 0.0, 1.0], 1, &mut floor), None);
}

#[test]
fn a_search_spread_over_frames_finds_the_same_way() {
    let from = [1.0, 0.0, 1.0];
    let mut routes = Routes::new([1.0, 0.0, 6.0], Grid::default());
    let at_once = routes.find(from, 3, &mut floor).unwrap();

    // Out of time in every frame: one new look in each.
    let mut routes = Routes::new([1.0, 0.0, 6.0], Grid::default());
    let mut search = Search::new(from, 3);
    let (mut frames, mut looks) = (0, 0);
    while !search.run(&mut routes, &mut || false, &mut |at| {
        looks += 1;
        floor(at)
    }) {
        frames += 1;
        assert!(frames < 20_000, "it never ends");
        assert_eq!(routes.from(from), None);
    }
    assert!(frames > 100 && looks <= frames + 1);
    assert_eq!(routes.from(from), Some(at_once));
}

#[test]
fn the_next_one_to_go_there_only_has_to_reach_a_known_way() {
    let mut routes = Routes::new([1.0, 0.0, 6.0], Grid::default());
    let mut looks = 0;
    let mut count = |at| {
        looks += 1;
        floor(at)
    };
    routes.find([1.0, 0.0, 1.0], 1, &mut count).unwrap();
    let first = std::mem::take(&mut looks);
    let mut count = |at| {
        looks += 1;
        floor(at)
    };
    let way = routes.find([3.0, 0.0, 2.4], 1, &mut count).unwrap();
    assert!(looks * 3 < first, "{looks} looks after {first}");
    walkable(way.points);
}

#[test]
fn someone_on_a_chair_starts_from_the_floor_beside_it() {
    let chair = |at: Point| {
        let on = (2.5..3.5).contains(&at[0]) && (2.0..3.0).contains(&at[2]);
        floor(at).filter(|_| !on)
    };
    let from = [3.0, 0.0, 2.5];
    let mut routes = Routes::new([8.5, 0.0, 1.0], Grid::default());
    assert_eq!(routes.find(from, 1, &mut { chair }), None);
    assert!(routes.find(from, 4, &mut { chair }).is_some());
}

#[test]
fn a_way_back_leaves_out_the_detours() {
    let walked = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 0.0, 1.0],
        [1.1, 0.0, 0.1],
        [1.0, 0.0, 2.0],
    ];
    let way = without_loops(&walked, 0.3);
    assert_eq!(way, [walked[0], walked[1], walked[4], walked[5]]);
}
