use super::*;
use crate::types::{HandPiece, PieceType};

struct TestPackedSfenSink {
    board: BoardArray,
    hands: [Hand; Color::COUNT],
    side_to_move: Color,
}

impl Default for TestPackedSfenSink {
    fn default() -> Self {
        Self {
            board: BoardArray::empty(),
            hands: [Hand::ZERO; Color::COUNT],
            side_to_move: Color::BLACK,
        }
    }
}

impl PackedSfenSink for TestPackedSfenSink {
    fn reset(&mut self, side_to_move: Color) {
        self.board = BoardArray::empty();
        self.hands = [Hand::ZERO; Color::COUNT];
        self.side_to_move = side_to_move;
    }

    fn set_piece(&mut self, square: Square, piece: Piece) {
        self.board.set(square, piece);
    }

    fn add_hand_piece(&mut self, color: Color, piece: HandPiece) {
        self.hands[color.to_index()].add(piece, 1);
    }
}

#[test]
fn test_packed_sfen_all_piece_box_codes_match_wire_format() {
    // 後手番、玉位置 80 と 0、空升 79 個に、歩香桂銀金角飛の駒箱符号を順に連結した固定値。
    let packed = PackedSfen::from_bytes([
        0xa1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x24, 0x49, 0x92,
        0x24, 0x49, 0x92, 0x94, 0x52, 0x4a, 0xad, 0xb5, 0xb6, 0xd6, 0x5a, 0x7b, 0xef, 0xfd, 0x7a,
        0xfd, 0x7e,
    ]);
    let sfen = "8k/9/9/9/9/9/9/9/K8 w - 1";
    let position = Position::from_sfen(sfen).expect("two-king position should parse");
    assert_eq!(position.try_to_packed_sfen(), Ok(packed));

    let mut decoded = Position::empty();
    decoded.set_packed_sfen(&packed, false, 1).expect("piece-box codes should decode");
    assert_eq!(decoded.to_sfen(None), sfen);
}

#[test]
fn test_packed_sfen_rejects_wrong_piece_box_inventory() {
    // 同じ盤面の駒箱を歩 54 枚で埋めると、256 ビットに収まっても駒種別の総数は不正。
    let packed = PackedSfen::from_bytes([
        0xa1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x24, 0x49, 0x92,
        0x24, 0x49, 0x92, 0x24, 0x49, 0x92, 0x24, 0x49, 0x92, 0x24, 0x49, 0x92, 0x24, 0x49, 0x92,
        0x24, 0x49,
    ]);
    assert_eq!(Position::sfen_unpack(&packed), Err(PackedSfenError::InvalidPieceCode));
}

#[test]
fn test_decode_into_matches_position_state_with_and_without_mirror() {
    let cases = [
        "lnsgkgsnl/1r5b1/ppppppppp/9/9/9/PPPPPPPPP/1B5R1/LNSGKGSNL b - 1",
        "l3k2nl/1r1sg1gp1/2np1s2p/p1p1pppR1/1p7/P1PPP1P1P/1PS2P3/2G1GS3/LN1K3NL w BPb 15",
        "l6nl/5+P1gk/2np1S3/p1p4Pp/3P2Sp1/1PPb2P1P/P5GS1/R8/LN4bKL w GR5pnsg 1",
    ];

    for sfen in cases {
        let position = Position::from_sfen(sfen).expect("sfen should parse");
        let packed = position.to_packed_sfen();

        let mut sink = TestPackedSfenSink::default();
        packed.decode_into(false, &mut sink).expect("packed sfen should decode");
        assert_eq!(sink.board, position.board);
        assert_eq!(sink.hands, position.hands);
        assert_eq!(sink.side_to_move, position.turn());

        packed.decode_into(true, &mut sink).expect("mirrored packed sfen should decode");
        assert_eq!(sink.board, mirror_board(&position.board));
        assert_eq!(sink.hands, position.hands);
        assert_eq!(sink.side_to_move, position.turn());
    }
}

#[test]
fn test_packed_sfen_rejects_invalid_king_square() {
    let mut data = [0u8; 32];
    let value = 83u16 << 1;
    data[0] = (value & 0xff) as u8;
    data[1] = (value >> 8) as u8;
    let packed = PackedSfen::from_bytes(data);

    assert_eq!(
        packed.try_flipped(),
        Err(PackedSfenError::InvalidKingSquare { color: Color::BLACK, square: 83 })
    );
    let mut sink = TestPackedSfenSink::default();
    assert_eq!(
        packed.decode_into(false, &mut sink),
        Err(PackedSfenError::InvalidKingSquare { color: Color::BLACK, square: 83 })
    );
    assert_eq!(
        Position::sfen_unpack(&packed),
        Err(PackedSfenError::InvalidKingSquare { color: Color::BLACK, square: 83 })
    );
}

#[test]
fn packed_sfen_missing_kings_preserve_payload_and_turn() {
    for turn in ["b", "w"] {
        for (middle, black, white) in [("4k4", 81, 40), ("4K4", 40, 81), ("9", 81, 81)] {
            // 1 一の歩は先頭が 10、1 二の歩は空き升に続いて 01 になる。
            for (top, first, second) in
                [("9/9", 0, 0), ("8P/9", 1, 0), ("9/8P", 0, 1), ("8L/9", 1, 1)]
            {
                let sfen = format!("{top}/9/9/{middle}/9/9/9/9 {turn} R2Pbs 1");
                let pos = Position::from_sfen(&sfen).unwrap();
                let packed = pos.try_to_packed_sfen().unwrap();
                let expected_black = if black == 81 { 81 + first } else { black };
                let expected_white = if white != 81 {
                    white
                } else if black == 81 {
                    81 + second
                } else {
                    81 + first
                };
                assert_eq!(packed.data[0] & 1, u8::from(turn == "w"));
                assert_eq!(packed.data[0] >> 1, expected_black);
                assert_eq!(packed.data[1] & 127, expected_white);
                let mut restored = Position::empty();
                restored.set_packed_sfen(&packed, false, 1).unwrap();
                assert_eq!(restored.to_sfen(None), pos.to_sfen(None));
                restored.set_packed_sfen(&packed, true, 1).unwrap();
                assert_eq!(restored.board, mirror_board(&pos.board));
                let flipped = packed.try_flipped().unwrap();
                assert_eq!(flipped, pos.to_packed_sfen_flipped());
                assert_eq!(flipped.try_flipped().unwrap(), packed);
            }
        }
    }
}

#[test]
fn test_packed_sfen_encoder_rejects_excess_inventory() {
    let position = Position::from_sfen("4k4/9/9/9/9/9/9/GGGGG4/4K4 b - 1")
        .expect("structurally parseable position");
    assert_eq!(
        position.try_to_packed_sfen(),
        Err(PackedSfenError::InvalidInventory { piece: PieceType::GOLD, count: 5, limit: 4 })
    );
}

fn mirror_board(board: &BoardArray) -> BoardArray {
    let mut mirrored = BoardArray::empty();
    for (sq, packed) in board.iter() {
        if packed.is_empty() {
            continue;
        }
        mirrored.set(sq.mirror_file(), packed);
    }
    mirrored
}

fn position_from_parts(
    board: BoardArray,
    hands: [Hand; Color::COUNT],
    side_to_move: Color,
    ply: Ply,
) -> Position {
    let mut pos = Position::empty();
    pos.board = board;
    pos.hands = hands;
    pos.set_side_to_move(side_to_move);
    pos.ply = ply;
    pos.rebuild_bitboards();

    pos.init_stack();
    pos
}

#[test]
fn test_packed_sfen_public_accessors_roundtrip_words_and_bytes() {
    let words = [
        0x2491_9320,
        0x8a34_ab0c,
        0x3897_5c85,
        0xef3c_7020,
        0xafa4_0899,
        0x2400_50f0,
        0x7c31_1201,
        0xbce1_f3e3,
    ];
    let packed = PackedSfen::from_le_u32_words(words);

    assert_eq!(packed.to_le_u32_words(), words);
    assert_eq!(PackedSfen::from_bytes(*packed.as_bytes()), packed);
    assert_eq!(
        packed.as_bytes(),
        &[
            0x20, 0x93, 0x91, 0x24, 0x0c, 0xab, 0x34, 0x8a, 0x85, 0x5c, 0x97, 0x38, 0x20, 0x70,
            0x3c, 0xef, 0x99, 0x08, 0xa4, 0xaf, 0xf0, 0x50, 0x00, 0x24, 0x01, 0x12, 0x31, 0x7c,
            0xe3, 0xf3, 0xe1, 0xbc,
        ]
    );
}

#[test]
fn test_packed_sfen_sbk_word_order_is_not_byte_order() {
    let word_greater = PackedSfen::from_le_u32_words([0x0000_0100, 0, 0, 0, 0, 0, 0, 0]);
    let word_less = PackedSfen::from_le_u32_words([0x0000_00ff, 0, 0, 0, 0, 0, 0, 0]);

    assert!(word_greater.as_bytes() < word_less.as_bytes());
    assert_eq!(word_greater.cmp_sbk_words(&word_less), std::cmp::Ordering::Greater);
}

#[test]
fn test_position_from_sfen_associated_function_matches_board_helper() {
    let sfen = "lnsgkgsnl/1r5b1/ppppppppp/9/9/9/PPPPPPPPP/1B5R1/LNSGKGSNL b - 1";
    let from_assoc = Position::from_sfen(sfen).expect("sfen should parse");
    let from_helper = crate::board::position_from_sfen(sfen).expect("sfen should parse");

    assert_eq!(from_assoc.to_sfen(None), from_helper.to_sfen(None));
}

#[test]
// PackedSfenの往復でSFENが一致するか確認
fn test_packed_sfen_roundtrip_matches_to_sfen() {
    let cases = [
        "lnsgkgsnl/1r5b1/ppppppppp/9/9/9/PPPPPPPPP/1B5R1/LNSGKGSNL b - 1",
        "l3k2nl/1r1sg1gp1/2np1s2p/p1p1pppR1/1p7/P1PPP1P1P/1PS2P3/2G1GS3/LN1K3NL w BPb 15",
        "l6nl/5+P1gk/2np1S3/p1p4Pp/3P2Sp1/1PPb2P1P/P5GS1/R8/LN4bKL w GR5pnsg 1",
    ];

    for sfen in cases {
        let pos = crate::board::position_from_sfen(sfen).expect("sfen should parse");
        let packed = pos.to_packed_sfen();

        let mut roundtrip = Position::empty();
        roundtrip
            .set_packed_sfen(&packed, false, pos.game_ply())
            .expect("packed sfen should decode");

        assert_eq!(roundtrip.to_sfen(None), pos.to_sfen(None), "PackedSfen roundtrip mismatch");
    }
}

#[test]
// PackedSfenのアンパックがSFEN生成と一致するか確認
fn test_packed_sfen_unpack_matches_to_sfen() {
    let cases = [
        "lnsgkgsnl/1r5b1/ppppppppp/9/9/9/PPPPPPPPP/1B5R1/LNSGKGSNL b - 1",
        "l3k2nl/1r1sg1gp1/2np1s2p/p1p1pppR1/1p7/P1PPP1P1P/1PS2P3/2G1GS3/LN1K3NL w BPb 15",
        "l6nl/5+P1gk/2np1S3/p1p4Pp/3P2Sp1/1PPb2P1P/P5GS1/R8/LN4bKL w GR5pnsg 1",
    ];

    for sfen in cases {
        let pos = crate::board::position_from_sfen(sfen).expect("sfen should parse");
        let packed = pos.to_packed_sfen();
        let unpacked = Position::sfen_unpack(&packed).expect("packed sfen should unpack");
        let expected = position_from_parts(pos.board, pos.hands, pos.turn(), 0);
        assert_eq!(unpacked, expected.to_sfen(None), "PackedSfen unpack mismatch");
    }
}

#[test]
// PackedSfenの左右反転が期待通りか確認
fn test_packed_sfen_mirror_matches_expected() {
    let sfen = "l6nl/5+P1gk/2np1S3/p1p4Pp/3P2Sp1/1PPb2P1P/P5GS1/R8/LN4bKL w GR5pnsg 1";
    let pos = crate::board::position_from_sfen(sfen).expect("sfen should parse");
    let packed = pos.to_packed_sfen();

    let mut mirrored = Position::empty();
    mirrored
        .set_packed_sfen(&packed, true, pos.game_ply())
        .expect("packed sfen should decode with mirror");

    let expected_board = mirror_board(&pos.board);
    let expected = position_from_parts(expected_board, pos.hands, pos.turn(), pos.game_ply());
    assert_eq!(mirrored.to_sfen(None), expected.to_sfen(None), "mirror result mismatch");
}

#[test]
// PSVのサンプルデータに対するPackedSfenの互換性を検証
fn test_packed_sfen_psv_samples_match_cshogi() {
    let samples = [
        PsvSample {
            sfen: "2+P1g2nl/3ps1k2/pp2p2p1/3+B1Pp1p/3P2nl1/1P4N2/P2GP1PPP/L4SSK1/+b4G1NL b 2RPgsp 1",
            packed: [
                0x20, 0x93, 0x91, 0x24, 0x0c, 0xab, 0x34, 0x8a, 0x85, 0x5c, 0x97, 0x38, 0x20, 0x70,
                0x3c, 0xef, 0x99, 0x08, 0xa4, 0xaf, 0xf0, 0x50, 0x00, 0x24, 0x01, 0x12, 0x31, 0x7c,
                0xe3, 0xf3, 0xe1, 0xbc,
            ],
            game_ply: 87,
        },
        PsvSample {
            sfen: "ln1g1gsn1/1r1s1k1bl/p2p1p1pp/2p1p1p2/1p6P/2PP5/PPB1PPPP1/2R2KS2/LNSG1G1NL b - 1",
            packed: [
                0x44, 0x1c, 0x63, 0x0a, 0x0c, 0xeb, 0x67, 0x22, 0x2c, 0x27, 0x49, 0x1c, 0xde, 0x44,
                0x3c, 0x48, 0x82, 0xf7, 0x4c, 0x82, 0x07, 0x29, 0x3e, 0x7e, 0x8e, 0xf5, 0x97, 0x14,
                0x96, 0x51, 0x22, 0x0c,
            ],
            game_ply: 17,
        },
        PsvSample {
            sfen: "l8/5+RSbk/p6gp/4pppp1/3P3g1/4SPP1l/P3P1G1b/3+r2SP1/LN3GK2 b SN2P2nl4p 1",
            packed: [
                0x34, 0x01, 0xc9, 0xf8, 0x89, 0xcf, 0x37, 0x5f, 0x82, 0x43, 0x8a, 0xe7, 0xf0, 0x27,
                0x05, 0x0f, 0xd2, 0x11, 0x40, 0xf0, 0x0f, 0x00, 0xc0, 0x32, 0x4a, 0x84, 0x01, 0x28,
                0x83, 0x24, 0x63, 0xad,
            ],
            game_ply: 96,
        },
        PsvSample {
            sfen: "lnkg2g1l/2s1Ps+R2/1p1ppg1pp/p1p2n3/7P1/PPPP3BP/1K2+bPp2/2S2s3/LNG4+RL b N2P 1",
            packed: [
                0x8a, 0xb6, 0x51, 0x12, 0x0c, 0xa4, 0xf8, 0xe0, 0xef, 0xfd, 0x83, 0xc4, 0xf9, 0xae,
                0xc4, 0x49, 0x24, 0xbe, 0x79, 0x25, 0x81, 0x53, 0x0a, 0xc7, 0xb3, 0x4a, 0xc2, 0x32,
                0x92, 0x82, 0x01, 0x28,
            ],
            game_ply: 111,
        },
        PsvSample {
            sfen: "l7l/2gsksg2/ppnpppn2/7rp/2p1S4/1R4P2/P1NPPP1PP/2G1KSG2/L6NL b B2Pb2p 1",
            packed: [
                0x56, 0xa5, 0x91, 0x24, 0x0c, 0xf8, 0x25, 0x2c, 0xde, 0x95, 0xf0, 0x70, 0x26, 0xe2,
                0x20, 0x1d, 0x82, 0x33, 0x11, 0x78, 0x57, 0x69, 0x79, 0x90, 0xfc, 0x60, 0x94, 0x08,
                0x03, 0xf0, 0x20, 0x9f,
            ],
            game_ply: 45,
        },
    ];

    for (idx, sample) in samples.iter().enumerate() {
        let packed_sfen = PackedSfen { data: sample.packed };
        let unpacked = Position::sfen_unpack(&packed_sfen).expect("packed sfen should unpack");
        let pos = crate::board::position_from_sfen(sample.sfen).expect("sample sfen should parse");
        assert_eq!(packed_sfen.turn(), pos.turn());
        assert_eq!(packed_sfen.try_flipped().unwrap(), pos.to_packed_sfen_flipped());
        let expected_unpacked = position_from_parts(pos.board, pos.hands, pos.turn(), 0);
        assert_eq!(unpacked, expected_unpacked.to_sfen(None), "PSV unpack mismatch at index {idx}");
        let pos = crate::board::position_from_sfen(sample.sfen).expect("sample sfen should parse");
        let expected = position_from_parts(pos.board, pos.hands, pos.turn(), sample.game_ply);
        let repacked = pos.to_packed_sfen();
        assert_eq!(repacked.data, sample.packed, "PSV repack mismatch at index {idx}");

        let mut roundtrip = Position::empty();
        roundtrip
            .set_packed_sfen(&packed_sfen, false, sample.game_ply)
            .expect("packed sfen should decode");
        assert_eq!(
            roundtrip.to_sfen(None),
            expected.to_sfen(None),
            "PSV set_packed_sfen mismatch at index {idx}"
        );
    }
}

struct PsvSample {
    sfen: &'static str,
    packed: [u8; 32],
    game_ply: u16,
}

#[test]
fn packed_sfen_flip_swaps_hands_and_preserves_missing_material() {
    let original = Position::from_sfen("8k/1+P7/9/9/9/9/9/9/K8 w R2Pbs 23").unwrap();
    let expected = Position::from_sfen("8k/9/9/9/9/9/9/7+p1/K8 b BSr2p 23").unwrap();
    let packed = original.to_packed_sfen();
    let flipped = packed.try_flipped().unwrap();
    assert_eq!(flipped, expected.to_packed_sfen());
    assert_eq!(flipped.turn(), Color::BLACK);
    assert_eq!(flipped.try_flipped().unwrap(), packed);
}

#[test]
fn packed_sfen_flip_rejects_invalid_payload_even_with_readable_turn() {
    let mut data = [0u8; 32];
    data[0] = 1;
    data[1] = 1;
    let packed = PackedSfen::from_bytes(data);
    assert_eq!(packed.turn(), Color::WHITE);
    assert!(packed.try_flipped().is_err());
}

#[test]
fn packed_sfen_flipped_matches_the_sfen_flip_rule() {
    const SFENS: &[&str] = &[
        "lnsgkgsnl/1r5b1/ppppppppp/9/9/9/PPPPPPPPP/1B5R1/LNSGKGSNL b - 1",
        "l6nl/5+P1gk/2np1S3/p1p4Pp/3P2Sp1/1PPb2P1P/P5GS1/R8/LN4bKL w RGgsn5p 1",
        "6n1l/2+S1k4/2lp4p/1np1B2b1/3PP4/1N1S3rP/1P2+pPP+p1/1p1G5/3KG2r1 b GSN2L4Pgs2p 1",
    ];

    for sfen in SFENS {
        let pos = Position::from_sfen(sfen).expect("valid fixture");
        let expected = Position::from_sfen(&pos.to_sfen_flipped(None)).expect("valid flipped sfen");

        assert_eq!(pos.to_packed_sfen_flipped(), expected.to_packed_sfen());
        let packed = pos.to_packed_sfen();
        let flipped = packed.try_flipped().unwrap();
        assert_eq!(flipped, expected.to_packed_sfen());
        assert_eq!(flipped.turn(), pos.turn().flip());
        assert_eq!(flipped.try_flipped().unwrap(), packed);

        let unpacked = Position::sfen_unpack(&pos.to_packed_sfen_flipped())
            .expect("flipped packed sfen unpacks");
        // PackedSfen は手数を持たないため、unpack 後の手数は 0 になる。
        assert_eq!(unpacked, expected.to_sfen(Some(0)));
    }
}
