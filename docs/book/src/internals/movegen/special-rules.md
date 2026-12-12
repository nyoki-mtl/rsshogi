# 特殊ルールと王手および合法性判定

将棋の指し手生成と合法性検査には、チェスには存在しない持ち駒の制約（二歩、打ち歩詰め、行き所のない駒）や、王手回避、王手生成、入玉宣言勝ちといった特殊アルゴリズムが必要となる。
本ページでは、`evasions.rs`、`checks.rs`、`legality.rs`、および `rules.rs` におけるこれらの内部実装を解説する。

---

## 1. 王手回避手生成（`evasions.rs`）

手番側の玉に王手がかかっている局面（`pos.is_in_check()`）では、通常の指し手生成ではなく専用の `generate_evasions` が呼び出される。
`StateHot` の `checkers` ビットボードに立っている王手駒の数（`checkers.count()`）によって、処理は 2 つに分岐する。

### 両王手（`checkers.count() >= 2`）の場合

2 枚の敵駒から同時に王手を受けている場合、1 枚の敵駒を捕獲したり 1 本の利きを合い駒で遮断したりしても、もう片方の王手駒の利きが残る。
したがって、**玉自身が敵の利きのないマスへ逃げる手のみ** が唯一の回避手段となる。
擬似合法手の生成では玉の移動先を絞り、合法手の生成では移動先への相手の利きまで検査する。

### 単王手（`checkers.count() == 1`）の場合

王手駒が 1 枚（`checker_sq`）のみのときは、以下の 3 種類の回避手を生成する。

1. **玉自身の移動**：玉の周囲 8 マスのうち、味方駒がなく、王手している飛び駒の貫通レイを避ける候補を生成する。合法手の生成ではさらに移動先に相手の利きがないことを確認する。
2. **王手駒の捕獲**：玉以外の味方駒で `checker_sq` に移動できる手を生成する。
3. **合い駒（移動合いと打つ合い）**：王手駒が飛び駒（香、角、飛、馬、龍）で玉と隣接していない場合、幾何テーブル `target = Bitboard::between(checker_sq, king_sq)` がそのまま遮断有効マスの集合となる。味方駒の `target` への移動手、および持ち駒の `target` への駒打ちを生成する。

---

## 2. 王手生成（`checks.rs`）と打ち駒優先ストリーミング

相手玉に王手をかける手だけを生成する `generate_checks` / `generate_checks_all` は、静止探索の王手生成や 1 手詰めソルバの中核を担う。
敵玉の位置を `enemy_king` とすると、王手になる手は **直接王手（Direct Check）** と **空き王手（Discovered Check）** の 2 経路から生成される。

### 直接王手と空き王手のビットボード抽出

1. **直接王手（移動後の駒自身が敵玉を睨む）**：`StateHot` に事前計算されている 9 スロットの [`CheckSquares`](../position/state-management.md) を参照する。
   駒種 `pt` の移動先候補と `check_squares(pt)` の論理積をとれば、そのまま不成での直接王手マスが得られる。
   さらに、成れる駒については移動元または移動先が敵陣（`promo_zone`）に含まれ、かつ移動先が `check_squares(promoted_pt)` に含まれる手を成りの直接王手として生成する。
2. **空き王手（味方駒が退くことで背後の味方飛び駒の利きが敵玉に通る）**：`StateHot` の `blockers_for_king(them)` には、「敵玉と味方の飛び駒の間を 1 枚だけで塞いでいる駒」がすでに記録されている。
   このうち味方の駒（`blockers_for_king(them) & our_pieces`）が、敵玉と移動元を結ぶ直線（`Bitboard::line(from, enemy_king)`）の外へ移動すれば、移動後の駒種にかかわらず必ず空き王手が成立する。
   直接王手と重複しないよう、直接王手にならなかった移動先のうち `!Bitboard::is_aligned(from, to, enemy_king)` を満たす手を空き王手として追加する。

### `generate_checks_all_move32_drop_first_into`（打ち駒優先生成）

1 手詰めソルバの打ち王手優先経路は、`generate_checks_all_move32_drop_first_into` で駒打ちの王手を先に調べる。
シンクが打ち切りを要求した場合、残りの王手の列挙を省ける。

---

## 3. 二歩と打ち歩詰めの判定

歩を打つ手（`DROP_PAWN`）を生成および検証する際には、将棋特有の 2 つの禁手検査が行われる。

### 二歩のビットマスク一括除外

先手または後手の盤上の歩のビットボード `our_pawns = pos.pieces(us, PieceType::PAWN)` を用いて、歩が存在する筋をビット演算で特定する。
63+18 分割された File-major レイアウトにより、各筋の 9 ビット（`0x1ff << (file * 9)`）と `our_pawns` の交差を調べるだけで、すでに味方の歩がある筋の空きマスを歩打ち候補から一括でマスク除外できる。

図では 2 筋と 8 筋以外に先手の歩がある。黄色のマスは、二歩、行き所、占有の条件を通る歩打ちの候補である。

<div id="live-nifu-1" style="width:550px;height:600px;margin:1rem auto;border:1px solid #ddd;"></div>
<script src="../../assets/shogi-board.js"></script>
<script>
{
  const { ShogiBoardAdapter } = RShogiBoard.installShogiBoardGlobals(window);
  const root = document.getElementById('live-nifu-1');
  const board = new ShogiBoardAdapter();
  board.mount(root);
  board.setOptions({ showHands: true });
  board.setPositionFromSFEN('lnsgk1snl/6gb1/p1pppp2p/6pR1/9/1rP6/P2PPPP1P/1BG6/LNS1KGSNL b 2P2p 1');
  board.goTo(0);
  const dropSquares = ['2c', '2e', '2f', '2g', '2h', '8b', '8c', '8d', '8e', '8g'];
  board.highlightSquares(dropSquares.map(sq => (Number(sq[0]) - 1) * 9 + sq.charCodeAt(1) - 97));
  board.setCircles([
    { square: '1g', color: 'rgba(220,50,50,0.7)', width: 1.5 },
    { square: '3g', color: 'rgba(220,50,50,0.7)', width: 1.5 },
    { square: '4g', color: 'rgba(220,50,50,0.7)', width: 1.5 },
    { square: '5g', color: 'rgba(220,50,50,0.7)', width: 1.5 },
    { square: '6g', color: 'rgba(220,50,50,0.7)', width: 1.5 },
    { square: '7f', color: 'rgba(220,50,50,0.7)', width: 1.5 },
    { square: '9g', color: 'rgba(220,50,50,0.7)', width: 1.5 },
  ]);
  window.liveNifu1 = board;
}
</script>

### 打ち歩詰めの盤面非破壊判定（`is_legal_drop`）

歩を打つマス `to` が敵玉のちょうど 1 マス前方（すなわち歩打ちによる王手）である場合、その手で敵玉が詰んでしまうと **打ち歩詰め（反則）** となる。
`Position::is_legal_pawn_drop` は、二歩を確認した上で、歩打ちが直接王手になる場合に `is_legal_drop(to)` を呼ぶ。
この判定では局面を更新せず、以下の応手を調べる。

1. **玉で歩を取る**。打ち先に攻め方の利きがなければ、玉が歩を取れる。
2. **玉以外の駒で歩を取る**。歩の打ち先に利く受け方の駒のうち、ピンされていない駒か、ピンを外さずに歩を取れる同じ筋の駒を探す。
3. **玉が別のマスへ逃げる**。歩を加えた占有集合を使い、受け方の駒がなく攻め方の利きも届かない隣接マスを探す。

応手があれば `true`、応手がなければ `false` を返す。

以下の局面では、先手が `1四`（`1d`）に歩を打つと `1三`（`1c`）の後手玉に王手がかかるが、後手は玉以外の駒で `1四` の歩を取ることも、玉自身でその歩を取ったり周囲へ逃げたりすることもできないため、`is_legal_drop` によって打ち歩詰め（非合法手）として拒否される。

<div id="live-uchifuzume-1" style="width:550px;height:600px;margin:1rem auto;border:1px solid #ddd;"></div>
<script>
{
  const { ShogiBoardAdapter } = RShogiBoard.installShogiBoardGlobals(window);
  const root = document.getElementById('live-uchifuzume-1');
  const board = new ShogiBoardAdapter();
  board.mount(root);
  board.setOptions({ showHands: true });
  board.setPositionFromSFEN('l1+R2+R3/6ggl/p3ppppk/2p1b4/6S2/2P+b3N1/P+p3PPP1/4G1SK1/1N3+p1N1 b Pg2sn2l4p 1');
  board.goTo(0);
  board.setArrows([
    { from: 'S:P', to: '1d', color: 'rgba(220,50,50,0.7)', width: 1.5 },
  ]);
  board.setCircles([
    { square: '1c', color: 'rgba(220,50,50,0.8)', width: 2.0 },
  ]);
  window.liveUchifuzume1 = board;
}
</script>

---

## 4. 擬似合法性（`is_pseudo_legal`）と完全合法性（`is_legal`）の検証

置換表（TT）や Killer Move テーブルから取り出した指し手は、指し手生成を経由せずに直接検査されるため、まず `is_pseudo_legal_move32` で現局面の盤面、持ち駒、二歩、行き所のない駒、および王手中の整合性を検証する。
`generate_all_legal_moves == false` は一部の不成を省く探索向けの指定であり、行き所のない駒の不成は `true` / `false` のどちらでも拒否する。
桂は先手の 1 段目と 2 段目、後手の 8 段目と 9 段目への移動で成りが必須となる。
打ち歩詰めの検査も擬似合法性の判定に含まれる。

完全な合法性を調べる `is_legal_move32` は、擬似合法性、成り条件、自玉の安全をまとめて検査する。
探索で検査を分割する場合は、`is_pseudo_legal_move32` と `is_legal_promote` を通した手に `is_legal_after_pseudo_move32` を使う。
最後の判定は、自玉の安全に関する以下の検査だけを行う。

1. **玉自身の移動の検査**：動かす駒が玉（`KING`）のとき、移動元 `from` を空けた占有状態 `occupied ^ from` において移動先 `to` に敵の利きがあれば自殺手として非合法とする。
2. **絶対ピンされた駒の移動検査**：玉以外の盤上駒を動かすとき、移動元 `from` が `blockers_for_king(us)`（絶対ピン集合）に含まれていなければ無条件で合法となる。含まれている場合は、`Bitboard::is_aligned(from, to, our_king)` が真（ピンされている直線上の移動またはピン元の敵駒の捕獲）であるときのみ合法となる。

駒打ちは擬似合法性の判定を通過していれば `is_legal_after_pseudo_move32` が `true` を返す。

以下の盤面では、`5二` の後手飛車が `5五` の先手玉を睨んでおり、その間にある `5三` の先手銀（オレンジ丸）が `blockers_for_king(BLACK)` に登録されている。
この銀は `5二` の飛車を取って王手線を消せる。`5四` は銀の利きに含まれず、斜め方向（`4二`、`6二`、`4四`、`6四`）への移動はピンにより非合法となる。

<div id="live-pin-1" style="width:550px;height:510px;margin:1rem auto;border:1px solid #ddd;"></div>
<script>
{
  const { ShogiBoardAdapter } = RShogiBoard.installShogiBoardGlobals(window);
  const root = document.getElementById('live-pin-1');
  const board = new ShogiBoardAdapter();
  board.mount(root);
  board.setOptions({ showHands: false });
  board.setPositionFromSFEN('9/4r4/4S4/9/4K4/9/9/9/9 b - 1');
  board.goTo(0);
  board.setArrows([
    { from: '5b', to: '5e', color: 'rgba(220,50,50,0.6)', width: 1.2 },
  ]);
  board.setCircles([
    { square: '5c', color: 'rgba(255,140,0,0.8)', width: 2.0 },
  ]);
  window.livePin1 = board;
}
</script>

---

## 5. 入玉宣言勝ち判定（`evaluate_declaration`）

`Position::evaluate_declaration()` は、`set_entering_king_rule()` で設定されたルールで宣言条件を評価する。
`None` と `Unset` では宣言できない。

点数制では、手番側の玉が敵陣に入り、王手を受けておらず、敵陣に玉以外の自駒が 10 枚以上必要になる。
敵陣の自駒と持ち駒は、大駒が 5 点、玉以外の小駒が 1 点で、`Point24` の宣言には両者とも 31 点、`Point27` は先手 28 点、後手 27 点を要する。
`Point24Handicap` と `Point27Handicap` は、ルール設定時の局面に欠けている駒の点数だけ後手の基準を下げる。

`TryRule` では、手番側の玉がトライ先（先手は `5一`、後手は `5九`）に 1 手で移動でき、そのマスに味方駒や相手の利きがないことを確認する。
`declaration_win_move()` は条件を満たす場合、点数制では `MOVE_WIN`、トライでは玉の着手を返し、成立しなければ `MOVE_NONE` を返す。
