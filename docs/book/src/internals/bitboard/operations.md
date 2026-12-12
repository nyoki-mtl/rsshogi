# 基本演算、幾何テーブル、SIMD 命令

`Bitboard` の基本演算は、128 ビット全体の集合演算（AND / OR / XOR / ANDNOT / 交差判定）と、立っているビットを 1 マスずつ取り出すビット走査（Bitscan）、および 2 マス間の幾何学的関係を引くルックアップテーブルの 3 要素から構成される。

---

## 128 ビット論理演算と SSE2 / SSE4.1 命令

x86_64 では、コンパイル対象の `target_feature` に応じて論理演算を実装する。
SSE2 が有効なビルドでは AND、OR、XOR と差集合 `and_not` に 128 ビットのイントリンシックを使う。
たとえば `a.and_not(b)` は `a & !b` を表し、SSE2 の `_mm_andnot_si128` には `b`、`a` の順に渡す。
`intersects` は SSE4.1 が有効なら `_mm_testz_si128(a, b) == 0`、それ以外では各 64 ビット要素の論理積で共通マスの有無を確認する。
CPU 機能の選択はビルド時に行う。Miri 用の分岐は演算ごとの実装で定めている。

### 実例 1：`by_piece[PAWN] & by_color[BLACK]` による先手歩の抽出

`BitboardSet` が保持する 2 つの基本ビットボード（駒種別 `by_piece[PAWN]` と手番別 `by_color[BLACK]`）から、1 回の AND 演算で先手の歩（`3七` と `7七`）だけを取り出す過程を 4 枚の盤面で並べて示す。

<div id="bb-examples-extract-flow" style="display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:1rem;margin:1rem auto;max-width:800px;">
  <div>
    <p style="text-align:center;margin:0 0 0.35rem;">1. position（元の局面）</p>
    <div id="bb-examples-position" style="width:100%;height:340px;border:1px solid #ddd;"></div>
  </div>
  <div>
    <p style="text-align:center;margin:0 0 0.35rem;">2. by_piece[PAWN]（すべての歩）</p>
    <div id="bb-examples-pawn-all" style="width:100%;height:340px;border:1px solid #ddd;"></div>
  </div>
  <div>
    <p style="text-align:center;margin:0 0 0.35rem;">3. by_color[BLACK]（先手の全駒）</p>
    <div id="bb-examples-black-all" style="width:100%;height:340px;border:1px solid #ddd;"></div>
  </div>
  <div>
    <p style="text-align:center;margin:0 0 0.35rem;">4. AND result（先手の歩のみ）</p>
    <div id="bb-examples-black-pawn-result" style="width:100%;height:340px;border:1px solid #ddd;"></div>
  </div>
</div>
<script src="../../assets/shogi-board.js"></script>
<script>
{
  const { ShogiBoardAdapter } = RShogiBoard.installShogiBoardGlobals(window);
  const sfen = '9/9/2p3p2/9/9/9/2P3P2/9/2S1K1S2 b - 1';
  const square = (file, rank) => (file - 1) * 9 + (rank - 1);
  const pawns = [
    square(3, 3), square(7, 3),
    square(3, 7), square(7, 7),
  ];
  const blackPieces = [
    square(3, 7), square(7, 7),
    square(3, 9), square(5, 9), square(7, 9),
  ];
  const blackPawns = [
    square(3, 7), square(7, 7),
  ];
  const boards = [
    ['bb-examples-position', []],
    ['bb-examples-pawn-all', pawns],
    ['bb-examples-black-all', blackPieces],
    ['bb-examples-black-pawn-result', blackPawns],
  ];
  for (const [id, highlights] of boards) {
    const root = document.getElementById(id);
    const board = new ShogiBoardAdapter();
    board.mount(root);
    board.setOptions({ showHands: false });
    board.setPositionFromSFEN(sfen);
    board.goTo(0);
    board.highlightSquares(highlights);
  }
}
</script>

### 実例 2：`attacks.and_not(our_pieces)` による味方駒の除外

`5五` の先手飛車の利き（`rook_attacks`）に対し、左隣の `6五` にある味方の歩がブロッカーになると同時に、`and_not(our_pieces)` によって移動先から除外される様子を示す。
青い矢印が移動可能な方向、赤い丸と赤矢印が味方駒によって遮断および除外されたマスである。

<div id="bb-examples-live-1" style="width:550px;height:510px;margin:1rem auto;border:1px solid #ddd;"></div>
<script>
{
  const { ShogiBoardAdapter } = RShogiBoard.installShogiBoardGlobals(window);
  const root = document.getElementById('bb-examples-live-1');
  const board = new ShogiBoardAdapter();
  board.mount(root);
  board.setOptions({ showHands: false });
  board.setPositionFromSFEN('9/9/9/9/3PR4/9/9/9/9 b - 1');
  board.goTo(0);
  board.setArrows([
    { from: '5e', to: '5a', color: 'rgba(0,120,215,0.6)', width: 1.2 },
    { from: '5e', to: '5i', color: 'rgba(0,120,215,0.6)', width: 1.2 },
    { from: '5e', to: '1e', color: 'rgba(0,120,215,0.6)', width: 1.2 },
    { from: '5e', to: '6e', color: 'rgba(220,50,50,0.4)', width: 0.8 },
  ]);
  board.setCircles([
    { square: '6e', color: 'rgba(220,50,50,0.7)', width: 1.5 },
  ]);
  window.bbExamples1 = board;
}
</script>

---

## AArch64 の NEON による利き判定

NEON が有効な AArch64 では、`Position` の利きの有無判定に 128 ビット SIMD 演算を使う。
歩、桂、銀系、金系の利きテーブルと駒種別ビットボードをそれぞれ AND で照合し、OR でまとめた結果を指定色の駒に絞る。
両方の 64 ビット領域を含む 4 つの 32 ビット要素の最大値を求め、非ゼロなら利きがあると判定する。
銀系と金系には馬、龍、玉の近接利きも含まれる。
角、飛車、香の飛び利きは占有状態に基づいて別途計算する。

Apple Silicon を含む通常の AArch64 ビルドでは、コンパイル対象の NEON を利用する。
NEON が無効なターゲットや Miri では、同じ意味を持つスカラー実装を使う。

## ビット走査（`lsb` / `pop_lsb`）と BMI1 命令

ビットボード内に立っているビット（`1`）の個数を数える `count()` と、最も小さいインデックスのマスを 1 つずつ取り出す `pop_lsb()` は、指し手生成ループの中核である。

### ポピュレーションカウント（`count`）

```rust
pub const fn count(&self) -> u32 {
    let parts = self.parts();
    parts[0].count_ones() + parts[1].count_ones()
}
```

`popcnt` が有効な x86_64 環境では、各 64 ビット要素に対するハードウェア `popcnt` 命令を使える。
NEON が有効な AArch64 では、コンパイラが `cnt` 命令を使う場合がある。
インライン化後に 128 ビット一括の処理へ統合される場合もあり、具体的なロードや水平加算の命令列はコンパイラと呼び出し方に依存する。
`const fn` のため、定数評価にも利用できる。

### 最下位ビットの抽出と消去（`pop_lsb` / `Iterator`）

`Bitboard::iter()` が返す `BitIter` は、ビットボードのコピーから `pop_lsb()` でマスを順に取り出す。
`pop_lsb()` は空なら `None` を返し、空でなければ次のように処理する。

1. `p[0]` に立っているビットがあれば、`trailing_zeros()` でマス番号を求めて最下位のビットを消す。
2. `p[0]` が空なら `p[1]` を調べ、求めたビット位置に 63 を加える。

最下位ビットの消去には、BMI1 を有効にした x86_64 ビルドで `_blsr_u64` を使い、それ以外では非ゼロ値 `x` に `x & (x - 1)` を適用する。
`unsafe` な `pop_lsb_unchecked()` を呼ぶ場合は、呼び出し側がビットボードの非空を保証する。

以下のアニメーションは、`2七`（`idx = 15`）、`5七`（`idx = 42`）、`8七`（`idx = 69`）の 3 枚の歩が立っているビットボードに対し、`pop_lsb()` を繰り返してインデックスの小さい順（`2七` → `5七` → `8七`）に 1 枚ずつ取り出して消去していく様子を示している。

<div id="ops-poplsb-demo" style="width:550px;height:510px;margin:1rem auto;border:1px solid #ddd;"></div>
<script>
{
  const { ShogiBoardAdapter } = RShogiBoard.installShogiBoardGlobals(window);
  const root = document.getElementById('ops-poplsb-demo');
  const board = new ShogiBoardAdapter();
  board.mount(root);
  board.setOptions({ showHands: false });
  board.animate([
    {
      sfen: '9/9/9/9/9/9/1P2P2P1/9/9 b - 1',
      circles: [
        { square: '2g', color: 'rgba(0,180,0,0.8)', width: 2.0 },
      ],
      arrows: [
        { from: '2g', to: '2f', color: 'rgba(0,120,215,0.5)' },
      ],
      duration: 2000,
    },
    {
      sfen: '9/9/9/9/9/9/4P2P1/9/9 b - 1',
      circles: [
        { square: '5g', color: 'rgba(0,180,0,0.8)', width: 2.0 },
      ],
      arrows: [
        { from: '5g', to: '5f', color: 'rgba(0,120,215,0.5)' },
      ],
      duration: 2000,
    },
    {
      sfen: '9/9/9/9/9/9/7P1/9/9 b - 1',
      circles: [
        { square: '8g', color: 'rgba(0,180,0,0.8)', width: 2.0 },
      ],
      arrows: [
        { from: '8g', to: '8f', color: 'rgba(0,120,215,0.5)' },
      ],
      duration: 2000,
    },
    {
      sfen: '9/9/9/9/9/9/9/9/9 b - 1',
      duration: 1500,
    },
  ], { loop: true, autoPlay: true });
  window.opsPopLsbDemo = board;
}
</script>

---

## 幾何学的ルックアップテーブル（`board/lookup.rs`）

2 つのマス間の直線関係（間にあるマス、貫通する直線、3 マスの同一直線判定）は、ピン（絶対ピン）検出、王手回避における合い駒生成、および 1 手詰めソルバの合法性判定で頻繁に利用される。
`crates/rsshogi/src/board/lookup.rs` では、これらをコンパイル時の `const` ブロックで `[[u128; 81]; 81]`（`packed_bits` 形式）として事前生成している。

### 1. `Bitboard::between(from, to)`（`BETWEEN` テーブル）

2 マス `from` と `to` が縦、横、斜めのいずれかの同一直線上に並んでいるとき、**両端（`from` と `to`）を除いた厳密にその間にあるマスの集合** を返す。
同一直線上にない場合や隣接している場合は `Bitboard::EMPTY` を返す。

- **王手回避での利用**：飛び駒（飛、角、香、馬、龍）による遠隔王手を受けた際、`Bitboard::between(checker_sq, king_sq)` がそのまま「合い駒（移動合いや打つ合い）によって王手を遮断できるマスの集合」となる。
- **ピン検出での利用**：敵の飛び駒と自玉の間の `between` と全体の占有ビットボード `occupied` の論理積をとり、そのビット数（`count()`）がちょうど `1` であれば、その 1 マスにある味方駒は絶対ピン（`blockers_for_king`）であると即座に判定できる。

以下の盤面では、`5二` の後手飛車と `5五` の先手玉に対する `Bitboard::between(5五, 5二)` の結果（`5三` と `5四` の 2 マス）をハイライト表示している。
この範囲に味方駒が `5三` の銀 1 枚だけ存在するため、`5三` の銀が絶対ピンであることが分かる。

<div id="ops-live-1" style="width:550px;height:510px;margin:1rem auto;border:1px solid #ddd;"></div>
<script>
{
  const { ShogiBoardAdapter } = RShogiBoard.installShogiBoardGlobals(window);
  const root = document.getElementById('ops-live-1');
  const board = new ShogiBoardAdapter();
  board.mount(root);
  board.setOptions({ showHands: false });
  board.setPositionFromSFEN('9/4r4/4S4/9/4K4/9/9/9/9 b - 1');
  board.goTo(0);
  board.setArrows([
    { from: '5b', to: '5e', color: 'rgba(220,50,50,0.7)', width: 1.5 },
  ]);
  board.highlightSquares([
    4 * 9 + 2,
    4 * 9 + 3,
  ]);
  board.setCircles([
    { square: '5e', color: 'rgba(0,120,215,0.8)', width: 2.0 },
    { square: '5b', color: 'rgba(220,50,50,0.6)', width: 1.5 },
  ]);
  window.opsLive1 = board;
}
</script>

### 2. `Bitboard::line(from, to)`（`LINE` テーブル）

2 マス `from` と `to` が縦、横、斜めの同一直線上に並んでいるとき、`from` と `to` を通り **盤端から盤端まで貫通する直線全体のマス集合** を返す。
同一直線上にない場合は `Bitboard::EMPTY` を返す。

- **ピンされた駒の移動可能判定**：絶対ピンされている味方駒（`from`）は、ピンしている敵駒と自玉を結ぶ直線（`Bitboard::line(from, king_sq)`）の上でしか移動できない。移動先候補ビットボードと `line(from, king_sq)` の AND をとるだけで、ピン方向から外れる非合法手を一括除外できる。

### 3. `Bitboard::is_aligned(from, to, king)`

3 つのマス `from`、`to`、`king` が縦、横、斜めの同一直線上にあり、かつ **`from` と `to` が `king` から見て同じ側（同じレイ方向）に存在するか** を判定する。

まず筋、段、筋と段の差、筋と段の和のいずれかが 3 マスで等しいことを確認する。
次に玉を起点とした `from` と `to` への変位の内積が正であることを確かめ、玉を挟んで反対側にあるマスを除外する。
この関数は `Position` のピン整合性確認や、`mate.rs`（1 手詰めソルバ）における玉方の応手の高速なピン安全性フィルタ（`surely_legal_defender_move`）で直接呼び出される。
