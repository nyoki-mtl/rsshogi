# Position と状態管理

`Position` は盤面、持ち駒、手番、手数、履歴を管理する。
マスから駒を引くときは盤面配列、駒種や陣営からマス集合を引くときは [`BitboardSet`](../bitboard/index.md) を使う。
玉の位置は先後別の `Square` として保持し、玉がいない側には `Square::NONE` を使う。
現在のキーや王手情報、巻き戻しに必要な捕獲駒は、履歴スタックの現在位置から参照する。

通常の着手では、盤面と持ち駒の変更とともにビットボードや玉位置を更新し、更新後のキーと王手情報を新しい履歴に書く。
巻き戻しでは駒配置を復元し、履歴の現在位置を 1 つ戻す。

## 指し手を適用する API

| メソッド | 呼び出し時の条件と結果 |
| :--- | :--- |
| `apply_move(mv)`、`apply_move32(mv)` | 検証済みの合法手を受け取る。リリースビルドでは合法性を全面的には再検査しない。更新条件の違反は panic になり得る。 |
| `try_apply_move32(mv)` | 合法性を検査して適用する。違反や手数の上限を検出した場合は、局面の変更前に `MoveError` を返す。 |
| `try_apply_move32_with_facts(mv)` | 合法性の検査と適用に加え、捕獲駒、王手の有無、適用後のキー、盤面差分を含む `MoveApplyFacts` を返す。 |
| `apply_move32_with_gives_check(mv, gives_check)` | 検証済みの合法手と、呼び出し側で計算した正しい王手フラグを受け取る。 |

16 ビットの `Move` は、外部入力を処理するときは `pos.move32_from_move(mv)` で展開してから `try_apply_move32` へ渡せる。
`undo_move32` は通常の巻き戻し API である。
`unsafe` な `undo_move32_unchecked` では、直前に `apply_move32` で適用した手を渡し、対応する履歴を巻き戻せることを呼び出し側が保証する。
着手と巻き戻しで使う駒情報の詳細は [指し手表現](../types/moves.md) を参照する。

## 内部整合性の検証（`validation` feature）

- `validate() -> Result<(), ValidationError>` は、玉の枚数、二歩、持ち駒上限、盤上と持ち駒を合わせた駒種別の総数、行き所のない駒を検査し、最初のエラーを返す。片玉など、玉の欠落を許容する。
- `is_valid() -> bool` は `validate().is_ok()` を返す。
- `validate_all() -> ValidationReport` は現在の局面について複数の問題をまとめて返し、玉の欠落も `NoKing` として報告する。

## 状態管理の詳細

- [StateStack と StateInfo の設計](state-management.md)
- [Zobrist ハッシュと差分更新](zobrist.md)
- [探索エンジンとの統合](search-integration.md)
