"""Type stubs for the SAZ2 self-play training format."""

from collections.abc import Sequence
from os import PathLike

from rsshogi.core import Move, Move32
from rsshogi.record import GameResult

MoveLike = Move | Move32 | int | str
GameResultLike = GameResult | int | str
PathArg = str | bytes | bytearray | PathLike[str] | PathLike[bytes]

class SazWdl:
    def __init__(self, win: int, draw: int, loss: int) -> None: ...
    @property
    def win(self) -> int: ...
    @property
    def draw(self) -> int: ...
    @property
    def loss(self) -> int: ...

class SazPolicyEntry:
    def __init__(
        self,
        mv: MoveLike,
        prior: int,
        raw_prior: int,
        visits: int,
        lower: int,
        upper: int,
    ) -> None: ...
    @property
    def mv(self) -> str: ...
    @property
    def prior(self) -> int: ...
    @property
    def raw_prior(self) -> int: ...
    @property
    def visits(self) -> int: ...
    @property
    def lower(self) -> int: ...
    @property
    def upper(self) -> int: ...

class SazPosition:
    def __init__(
        self,
        played: MoveLike,
        root_wdl: SazWdl,
        outcome_wdl: SazWdl,
        raw_wdl: SazWdl,
        raw_mate: int,
        raw_moves_left: int,
        plies_left: int,
        requested_visits: int,
        target_weight_milli: int,
        exploration_flags: int,
        policy: Sequence[SazPolicyEntry],
        mate: int | None = ...,
    ) -> None: ...
    @property
    def played(self) -> str: ...
    @property
    def root_wdl(self) -> SazWdl: ...
    @property
    def outcome_wdl(self) -> SazWdl: ...
    @property
    def raw_wdl(self) -> SazWdl: ...
    @property
    def raw_mate(self) -> int: ...
    @property
    def raw_moves_left(self) -> int: ...
    @property
    def plies_left(self) -> int: ...
    @property
    def requested_visits(self) -> int: ...
    @property
    def target_weight_milli(self) -> int: ...
    @property
    def exploration_flags(self) -> int: ...
    @property
    def mate(self) -> int | None: ...
    @property
    def policy(self) -> list[SazPolicyEntry]: ...

class SazGame:
    def __init__(
        self,
        stem: str | bytes | bytearray,
        game_result: GameResultLike,
        termination_reason: int,
        entering_king_rule: int,
        positions: Sequence[SazPosition],
    ) -> None: ...
    @property
    def stem_packed_sfen(self) -> bytes: ...
    @property
    def game_result(self) -> GameResult: ...
    @property
    def termination_reason(self) -> int: ...
    @property
    def entering_king_rule(self) -> int: ...
    @property
    def positions(self) -> list[SazPosition]: ...

class SazMoveQ:
    """Move-Q observation for one position. Float values are stored as IEEE 754 f32."""

    def __init__(
        self,
        best_index: int,
        best_q: float,
        played_q: float,
        best_draw: float,
        best_moves_left: float,
    ) -> None: ...
    @property
    def best_index(self) -> int: ...
    @property
    def best_q(self) -> float: ...
    @property
    def played_q(self) -> float: ...
    @property
    def best_draw(self) -> float: ...
    @property
    def best_moves_left(self) -> float: ...

class SazChunk:
    """Decoded SAZ2 chunk (v4 or v5). `move_q` is `None` for v4 chunks."""

    @property
    def games(self) -> list[SazGame]: ...
    @property
    def move_q(self) -> list[list[SazMoveQ | None]] | None: ...

def write_sazpack(games: Sequence[SazGame]) -> bytes:
    """Serialize games as a SAZ2 v4 chunk."""
    ...

def write_sazpack_file(path: PathArg, games: Sequence[SazGame]) -> None:
    """Write games to a file as a SAZ2 v4 chunk."""
    ...

def decode_sazpack(data: bytes | bytearray) -> list[SazGame]:
    """Decode a SAZ2 v4 or v5 chunk and return games.

    For v5 chunks, the move-q section is fully validated and then discarded.
    Use `decode_sazpack_with_move_q` to read move-q observations.
    """
    ...

def decode_sazpack_file(path: PathArg) -> list[SazGame]:
    """Read and decode a SAZ2 v4 or v5 file and return games.

    For v5 chunks, the move-q section is fully validated and then discarded.
    Use `decode_sazpack_file_with_move_q` to read move-q observations.
    """
    ...

def write_sazpack_with_move_q(
    games: Sequence[SazGame],
    move_q: Sequence[Sequence[SazMoveQ | None]],
) -> bytes:
    """Serialize games and per-position move-q observations as a SAZ2 v5 chunk."""
    ...

def write_sazpack_file_with_move_q(
    path: PathArg,
    games: Sequence[SazGame],
    move_q: Sequence[Sequence[SazMoveQ | None]],
) -> None:
    """Write games and per-position move-q observations to a file as a SAZ2 v5 chunk."""
    ...

def decode_sazpack_with_move_q(data: bytes | bytearray) -> SazChunk:
    """Decode a SAZ2 v4 or v5 chunk together with optional move-q observations."""
    ...

def decode_sazpack_file_with_move_q(path: PathArg) -> SazChunk:
    """Read and decode a SAZ2 v4 or v5 file together with optional move-q observations."""
    ...

__all__ = [
    "SazChunk",
    "SazGame",
    "SazMoveQ",
    "SazPolicyEntry",
    "SazPosition",
    "SazWdl",
    "decode_sazpack",
    "decode_sazpack_file",
    "decode_sazpack_file_with_move_q",
    "decode_sazpack_with_move_q",
    "write_sazpack",
    "write_sazpack_file",
    "write_sazpack_file_with_move_q",
    "write_sazpack_with_move_q",
]
