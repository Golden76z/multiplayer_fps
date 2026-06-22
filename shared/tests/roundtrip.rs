//! Round-trip tests for the map format and the UDP wire protocol.

use shared::config::{self, Stance};
use shared::map::{Cell, MapFile};
use shared::proto::*;
use shared::wire;

fn sample_map() -> MapFile {
    MapFile::from_rows(
        "test",
        vec![
            "#####".into(),
            "#S..#".into(),
            "#.#.#".into(),
            "#..S#".into(),
            "#####".into(),
        ],
    )
    .unwrap()
}

#[test]
fn map_dimensions_and_cells() {
    let m = sample_map();
    assert_eq!(m.width, 5);
    assert_eq!(m.height, 5);
    assert_eq!(m.cell(0, 0), Cell::Wall);
    assert_eq!(m.cell(1, 1), Cell::Spawn);
    assert_eq!(m.cell(2, 2), Cell::Wall);
    assert_eq!(m.cell(2, 1), Cell::Floor);
    // out of bounds is solid
    assert_eq!(m.cell(99, 99), Cell::Wall);
}

#[test]
fn map_spawns_and_enclosure() {
    let m = sample_map();
    let spawns = m.spawns();
    assert_eq!(spawns.len(), 2);
    assert!(spawns.contains(&(1, 1)));
    assert!(spawns.contains(&(3, 3)));
    assert!(m.fully_enclosed());
}

#[test]
fn map_ron_roundtrip() {
    let m = sample_map();
    let ron = m.to_ron().expect("serialize");
    let back = MapFile::from_ron(&ron).expect("deserialize");
    assert_eq!(back.width, m.width);
    assert_eq!(back.height, m.height);
    assert_eq!(back.rows, m.rows);
}

#[test]
fn rejects_ragged_map() {
    let bad = MapFile::from_rows("bad", vec!["###".into(), "##".into()]);
    assert!(bad.is_err());
}

#[test]
fn client_msgs_roundtrip() {
    let msgs = vec![
        ClientMsg::Connect { name: "Damien".into() },
        ClientMsg::VoteLevel { level: 2 },
        ClientMsg::Input {
            input_seq: 42,
            buttons: BTN_FWD | BTN_SPRINT | BTN_SHOOT,
            weapon: WEAPON_ROCKET,
            yaw: 1.25,
            pitch: -0.5,
            dt: 0.016,
        },
        ClientMsg::Disconnect,
        ClientMsg::Ping { t_ms: 123_456 },
    ];
    for m in &msgs {
        let bytes = wire::encode(m).expect("encode");
        let back: ClientMsg = wire::decode(&bytes).expect("decode");
        // compare via debug formatting (no PartialEq on the enums)
        assert_eq!(format!("{m:?}"), format!("{back:?}"));
    }
}

#[test]
fn server_msgs_roundtrip() {
    let player = PlayerState {
        id: 1,
        pos: [4.0, 1.6, 8.0],
        yaw: 0.7,
        pitch: 0.0,
        hp: 100,
        weapon: WEAPON_BLASTER,
        stance: Stance::Walk.as_u8(),
        frags: 3,
        alive: true,
    };
    let proj = ProjectileState {
        id: 7,
        pos: [1.0, 1.0, 1.0],
        vel: [25.0, 0.0, 0.0],
        owner: 1,
    };
    let msgs = vec![
        ServerMsg::Accepted {
            player_id: 1,
            tick_rate: config::TICK_RATE,
            frag_limit: config::DEFAULT_FRAG_LIMIT,
        },
        ServerMsg::Rejected { reason: "full".into() },
        ServerMsg::Lobby {
            players: vec![(1, "Damien".into()), (2, "Bot-1".into())],
            votes: [0, 1, 0],
        },
        ServerMsg::MatchStart { map: "level2".into() },
        ServerMsg::Snapshot {
            tick: 999,
            phase: Phase::Playing,
            players: vec![player.clone()],
            projectiles: vec![proj],
        },
        ServerMsg::MatchOver { standings: vec![player] },
        ServerMsg::Event {
            event_seq: 5,
            kind: EventKind::Death { victim: 2, killer: 1 },
        },
        ServerMsg::Pong { t_ms: 123_456 },
    ];
    for m in &msgs {
        let bytes = wire::encode(m).expect("encode");
        let back: ServerMsg = wire::decode(&bytes).expect("decode");
        assert_eq!(format!("{m:?}"), format!("{back:?}"));
    }
}

#[test]
fn full_packet_with_header_roundtrip() {
    let h = Header::new(10, 9, 0xFFFF_FFFF);
    let msg = ClientMsg::Ping { t_ms: 1 };
    let bytes = wire::encode_client(&h, &msg).expect("encode");
    let (h2, m2) = wire::decode_client(&bytes).expect("decode");
    assert_eq!(h2.protocol_id, config::PROTOCOL_ID);
    assert_eq!(h2.seq, 10);
    assert_eq!(h2.ack, 9);
    assert_eq!(format!("{msg:?}"), format!("{m2:?}"));
}

#[test]
fn snapshot_under_mtu_for_max_players() {
    // A full lobby's snapshot must fit under the MTU cap.
    let players: Vec<PlayerState> = (0..config::MAX_PLAYERS as u16)
        .map(|i| PlayerState {
            id: i,
            pos: [i as f32, 1.6, i as f32],
            yaw: 0.0,
            pitch: 0.0,
            hp: 100,
            weapon: 0,
            stance: 1,
            frags: 0,
            alive: true,
        })
        .collect();
    let msg = ServerMsg::Snapshot {
        tick: 1,
        phase: Phase::Playing,
        players,
        projectiles: vec![],
    };
    let h = Header::new(1, 0, 0);
    let bytes = wire::encode_server(&h, &msg).expect("encode");
    assert!(
        bytes.len() <= wire::MAX_PACKET,
        "snapshot {} bytes exceeds MTU cap {}",
        bytes.len(),
        wire::MAX_PACKET
    );
}

#[test]
fn stance_roundtrips() {
    for s in [Stance::Crouch, Stance::Walk, Stance::Sprint] {
        assert_eq!(Stance::from_u8(s.as_u8()), s);
    }
    assert_eq!(config::cell_center(0, 0), (2.0, 2.0));
    assert_eq!(config::cell_center(1, 2), (6.0, 10.0));
}
