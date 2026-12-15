from __future__ import annotations

import struct
from pathlib import Path

import pytest

rsshogi = pytest.importorskip("rsshogi")

HIRATE_SFEN = "lnsgkgsnl/1r5b1/ppppppppp/9/9/9/PPPPPPPPP/1B5R1/LNSGKGSNL b - 1"


def _wdl(win: int, draw: int, loss: int) -> object:
    return rsshogi.sazpack.SazWdl(win, draw, loss)


def _entry(
    move: str,
    *,
    prior: int,
    visits: int,
    lower: int = 0,
    upper: int = 2,
    raw_prior: int | None = None,
) -> object:
    return rsshogi.sazpack.SazPolicyEntry(
        move,
        prior,
        prior if raw_prior is None else raw_prior,
        visits,
        lower,
        upper,
    )


def _fixture_game() -> object:
    """SAZ2の主要fieldを持つ平手2局面fixture。"""
    saz = rsshogi.sazpack
    return saz.SazGame(
        HIRATE_SFEN,
        rsshogi.record.GameResult.BLACK_WIN,
        7,  # MaxGamePlies
        0,  # EnteringKingRule::None
        [
            saz.SazPosition(
                "7g7f",
                _wdl(32_768, 16_383, 16_384),
                _wdl(65_535, 0, 0),
                _wdl(30_000, 5_535, 30_000),
                12_345,
                640,
                2,
                1_000,
                750,
                1,
                [
                    _entry("7g7f", prior=40_000, visits=810),
                    _entry("2g2f", prior=15_000, visits=155),
                    _entry("6g6f", prior=10_535, visits=50),
                ],
                mate=5,
            ),
            saz.SazPosition(
                "3c3d",
                _wdl(10_000, 20_000, 35_535),
                _wdl(0, 0, 65_535),
                _wdl(30_000, 5_535, 30_000),
                12_345,
                640,
                1,
                1_000,
                1_000,
                0,
                [_entry("3c3d", prior=65_535, visits=1_000)],
            ),
        ],
    )


def _game_with_policy(policy: list[object]) -> object:
    """policyだけ差し替えた1局面のfixture。SazPositionのfieldは書き換えられない。"""
    saz = rsshogi.sazpack
    return saz.SazGame(
        HIRATE_SFEN,
        rsshogi.record.GameResult.BLACK_WIN,
        7,
        0,
        [
            saz.SazPosition(
                "7g7f",
                _wdl(32_768, 16_383, 16_384),
                _wdl(65_535, 0, 0),
                _wdl(30_000, 5_535, 30_000),
                12_345,
                640,
                2,
                1_000,
                750,
                1,
                policy,
                mate=5,
            )
        ],
    )


def test_sazpack_roundtrip_preserves_fields() -> None:
    saz = rsshogi.sazpack
    data = saz.write_sazpack([_fixture_game()])
    assert data[:4] == b"SAZ2"

    games = saz.decode_sazpack(data)
    assert len(games) == 1
    decoded = games[0]

    assert decoded.game_result == rsshogi.record.GameResult.BLACK_WIN
    assert decoded.termination_reason == 7
    assert decoded.entering_king_rule == 0
    assert [position.played for position in decoded.positions] == ["7g7f", "3c3d"]

    first = decoded.positions[0]
    assert (first.root_wdl.win, first.root_wdl.draw, first.root_wdl.loss) == (
        32_768,
        16_383,
        16_384,
    )
    assert (first.outcome_wdl.win, first.outcome_wdl.draw, first.outcome_wdl.loss) == (
        65_535,
        0,
        0,
    )
    assert first.plies_left == 2
    assert first.requested_visits == 1_000
    assert first.target_weight_milli == 750
    assert first.exploration_flags == 1
    assert first.mate == 5


def test_sazpack_policy_preserves_prior_and_cumulative_visits() -> None:
    game = rsshogi.sazpack.decode_sazpack(rsshogi.sazpack.write_sazpack([_fixture_game()]))[0]
    entries = game.positions[0].policy

    assert [(entry.mv, entry.prior) for entry in entries] == [
        ("7g7f", 40_000),
        ("2g2f", 15_000),
        ("6g6f", 10_535),
    ]
    assert [entry.visits for entry in entries] == [810, 155, 50]
    assert [(entry.lower, entry.upper) for entry in entries] == [(0, 2), (0, 2), (0, 2)]


def test_sazpack_raw_network_outputs_survive_a_roundtrip() -> None:
    """rawはsearch由来の量と別fieldなので、混線していないことを往復で確かめる。"""
    saz = rsshogi.sazpack
    # priorとraw_priorをそれぞれ独立に合計65535の別分布にする。
    game = _game_with_policy(
        [
            _entry("7g7f", prior=40_000, visits=810, raw_prior=20_000),
            _entry("2g2f", prior=15_000, visits=155, raw_prior=45_535),
            _entry("6g6f", prior=10_535, visits=50, raw_prior=0),
        ]
    )

    decoded = saz.decode_sazpack(saz.write_sazpack([game]))[0]
    first = decoded.positions[0]

    assert [(entry.prior, entry.raw_prior) for entry in first.policy] == [
        (40_000, 20_000),
        (15_000, 45_535),
        (10_535, 0),
    ]
    assert (first.raw_wdl.win, first.raw_wdl.draw, first.raw_wdl.loss) == (30_000, 5_535, 30_000)
    assert (first.root_wdl.win, first.root_wdl.draw, first.root_wdl.loss) == (
        32_768,
        16_383,
        16_384,
    )
    assert first.raw_mate == 12_345
    assert first.raw_moves_left == 640
    # raw_moves_leftはmoves-left headの予測、plies_leftは対局結果由来で、別の量。
    assert first.plies_left == 2


def test_sazpack_rejects_raw_prior_distribution_that_does_not_sum_to_total() -> None:
    saz = rsshogi.sazpack
    # priorだけ正しくraw_priorが不正な payload を通さない。
    game = _game_with_policy(
        [
            _entry("7g7f", prior=40_000, visits=810, raw_prior=1),
            _entry("2g2f", prior=15_000, visits=155, raw_prior=1),
            _entry("6g6f", prior=10_535, visits=50, raw_prior=1),
        ]
    )

    with pytest.raises(ValueError):
        saz.write_sazpack([game])


def test_sazpack_moves_map_to_compact_labels() -> None:
    game = rsshogi.sazpack.decode_sazpack(rsshogi.sazpack.write_sazpack([_fixture_game()]))[0]
    colors = [rsshogi.types.Color.BLACK, rsshogi.types.Color.WHITE]

    labels = [
        rsshogi.policy.compact_move_label(position.played, color)
        for position, color in zip(game.positions, colors, strict=True)
    ]
    assert all(label is not None for label in labels)
    assert all(0 <= label < rsshogi.policy.COMPACT_MOVE_LABEL_COUNT for label in labels)


def test_sazpack_file_io(tmp_path: Path) -> None:
    saz = rsshogi.sazpack
    path = tmp_path / "sample.saz"
    saz.write_sazpack_file(path, [_fixture_game()])
    games = saz.decode_sazpack_file(path)
    assert len(games) == 1
    assert [position.played for position in games[0].positions] == ["7g7f", "3c3d"]


def test_sazpack_optional_mate_roundtrip() -> None:
    game = rsshogi.sazpack.decode_sazpack(rsshogi.sazpack.write_sazpack([_fixture_game()]))[0]
    assert game.positions[0].mate == 5
    assert game.positions[1].mate is None


def test_sazpack_rejects_invalid_distribution_sum() -> None:
    saz = rsshogi.sazpack
    game = saz.SazGame(
        HIRATE_SFEN,
        rsshogi.record.GameResult.BLACK_WIN,
        7,
        0,
        [
            saz.SazPosition(
                "7g7f",
                _wdl(1, 2, 3),
                _wdl(65_535, 0, 0),
                _wdl(30_000, 5_535, 30_000),
                12_345,
                640,
                1,
                1,
                1_000,
                0,
                [_entry("7g7f", prior=65_535, visits=1)],
            )
        ],
    )
    with pytest.raises(ValueError, match="distribution"):
        saz.write_sazpack([game])


def test_sazpack_roundtrips_an_adjudicated_draw() -> None:
    saz = rsshogi.sazpack
    base = _fixture_game()
    game = saz.SazGame(
        HIRATE_SFEN,
        rsshogi.record.GameResult.DRAW_BY_ADJUDICATION,
        9,  # Adjudication
        0,
        list(base.positions),
    )

    decoded = saz.decode_sazpack(saz.write_sazpack([game]))[0]

    assert decoded.game_result == rsshogi.record.GameResult.DRAW_BY_ADJUDICATION
    assert decoded.game_result.is_draw()
    assert decoded.termination_reason == 9


def test_sazpack_rejects_an_unknown_termination_reason() -> None:
    saz = rsshogi.sazpack
    data = bytearray(saz.write_sazpack([_fixture_game()]))
    data[10 + 32 + 1] = 10
    with pytest.raises(ValueError, match="termination reason"):
        saz.decode_sazpack(bytes(data))


def test_sazpack_rejects_invalid_magic() -> None:
    saz = rsshogi.sazpack
    data = bytearray(saz.write_sazpack([_fixture_game()]))
    data[0] = ord("X")
    with pytest.raises(ValueError, match="sazpack"):
        saz.decode_sazpack(bytes(data))


def test_sazpack_rejects_a_version_two_chunk() -> None:
    """Version 2 stores two visit counters per entry, so it must not be read as version 4."""
    saz = rsshogi.sazpack
    data = bytearray(saz.write_sazpack([_fixture_game()]))
    assert data[4] == 4
    data[4] = 2
    with pytest.raises(ValueError, match="version"):
        saz.decode_sazpack(bytes(data))


def test_sazpack_rejects_a_version_three_chunk() -> None:
    """Version 3 shares the layout but not the termination-reason domain, so it is refused."""
    saz = rsshogi.sazpack
    data = bytearray(saz.write_sazpack([_fixture_game()]))
    data[4] = 3
    with pytest.raises(ValueError, match="version"):
        saz.decode_sazpack(bytes(data))


def test_sazpack_move_q_roundtrip(tmp_path: Path) -> None:
    saz = rsshogi.sazpack
    game = _fixture_game()
    best = saz.SazMoveQ(
        best_index=2,
        best_q=0.75,
        played_q=-0.0,
        best_draw=0.125,
        best_moves_left=32.5,
    )
    data = saz.write_sazpack_with_move_q((game, game), ((best, None), (None, None)))
    path = tmp_path / "move-q.saz"
    saz.write_sazpack_file_with_move_q(bytearray(str(path).encode()), [game, game], [[best, None], [None, None]])
    assert path.read_bytes() == data
    assert data[4] == 5
    v4_data = saz.write_sazpack([game, game])
    assert data[5 : len(v4_data)] == v4_data[5:]

    for chunk in (
        saz.decode_sazpack_with_move_q(bytearray(data)),
        saz.decode_sazpack_file_with_move_q(str(path).encode()),
    ):
        assert isinstance(chunk, saz.SazChunk)
        assert saz.write_sazpack(chunk.games) == v4_data
        assert chunk.move_q is not None
        first, second = chunk.move_q
        assert first[1] is None
        assert second == [None, None]
        record = first[0]
        assert isinstance(record, saz.SazMoveQ)
        assert record.best_index == 2
        assert record.best_q == 0.75
        assert struct.pack("<f", record.played_q) == b"\x00\x00\x00\x80"
        assert record.best_draw == 0.125
        assert record.best_moves_left == 32.5
        with pytest.raises(AttributeError):
            record.best_index = 0
        with pytest.raises(AttributeError):
            chunk.move_q = None

    assert saz.write_sazpack(saz.decode_sazpack(data)) == v4_data
    assert saz.write_sazpack(saz.decode_sazpack_file(path)) == v4_data


def test_sazpack_move_q_distinguishes_v4_from_all_missing_v5(tmp_path: Path) -> None:
    saz = rsshogi.sazpack
    game = _fixture_game()
    path = tmp_path / "v4.saz"
    saz.write_sazpack_file(str(path), [game])
    assert path.read_bytes()[4] == 4
    assert saz.decode_sazpack_file_with_move_q(str(path)).move_q is None
    assert saz.decode_sazpack_with_move_q(saz.write_sazpack([game])).move_q is None
    missing = saz.write_sazpack_with_move_q([game], [[None, None]])
    assert saz.decode_sazpack_with_move_q(missing).move_q == [[None, None]]
    assert saz.decode_sazpack_with_move_q(saz.write_sazpack_with_move_q([], [])).move_q == []


@pytest.mark.parametrize(
    ("position_count", "best_index", "best_q", "message"),
    [
        (1, 0, 0.5, "position count mismatch"),
        (2, 3, 0.5, "best_index out of range"),
        (2, 0, float("nan"), "non-finite move-q value"),
    ],
)
def test_sazpack_move_q_writers_reject_invalid_values(
    tmp_path: Path, position_count: int, best_index: int, best_q: float, message: str
) -> None:
    saz = rsshogi.sazpack
    games = [_fixture_game()]
    move_q = [[saz.SazMoveQ(best_index, best_q, 0.25, 0.0, 10.0)] + [None] * (position_count - 1)]
    path = tmp_path / "invalid.saz"
    with pytest.raises(ValueError, match=message):
        saz.write_sazpack_with_move_q(games, move_q)
    with pytest.raises(ValueError, match=message):
        saz.write_sazpack_file_with_move_q(str(path), games, move_q)
    assert not path.exists()


def test_sazpack_all_decoders_validate_move_q_section(tmp_path: Path) -> None:
    saz = rsshogi.sazpack
    data = bytearray(saz.write_sazpack_with_move_q([_fixture_game()], [[None, None]]))
    data[-1] = 0x80
    path = tmp_path / "invalid.saz"
    path.write_bytes(data)
    for decode in (saz.decode_sazpack_with_move_q, saz.decode_sazpack):
        with pytest.raises(ValueError, match="non-zero move-q bitmap padding"):
            decode(data)
    for decode_file in (saz.decode_sazpack_file_with_move_q, saz.decode_sazpack_file):
        with pytest.raises(ValueError, match="non-zero move-q bitmap padding"):
            decode_file(str(path))
