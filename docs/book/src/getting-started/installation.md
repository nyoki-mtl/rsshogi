# インストール

## Python パッケージの導入

Python 3.10 以降が必要です。
利用する Python 環境で標準パッケージ `rsshogi` をインストールします。

```console
python -m pip install rsshogi
```

### 配布済み wheel を使う

標準版の wheel は Windows x86_64、macOS（Intel と Apple Silicon）、Linux（x86_64 と AArch64）向けに配布しています。
利用する Python とプラットフォームに合う wheel があれば、コンパイラの準備なしでインストールできます。
配布ファイルは [PyPI の標準版](https://pypi.org/project/rsshogi/#files)で確認できます。

wheel がなくソース配布物からビルドする場合は、Rust 1.95 以降と、ビルド対象に対応した C コンパイラが必要です。

### AVX2 最適化版（x86_64 CPU 向け）

AVX2 命令に対応する x86_64 環境では、AVX2 を有効にした `rsshogi-avx2` を選べます。
バインディングと Rust コアの双方で AVX2 を有効にしたビルドです。
配布ファイルは [PyPI の AVX2 版](https://pypi.org/project/rsshogi-avx2/#files)で確認できます。

```console
python -m pip install rsshogi-avx2
```

> [!IMPORTANT]
> どちらの配布パッケージも `import rsshogi` で使います。
> モジュールのファイルが重複するため、仮想環境ごとに片方だけをインストールしてください。

同じ環境で標準版から AVX2 版へ切り替える場合は、いったん両方をアンインストールします。

```console
python -m pip uninstall -y rsshogi rsshogi-avx2
python -m pip install rsshogi-avx2
```

### インストールの確認

```python
import rsshogi

print(rsshogi.__version__)
```

## Rust クレートの導入

Rust 1.95 以降が必要です。
Cargo プロジェクトのディレクトリで依存関係を追加します。

```console
cargo add rsshogi
```

`Cargo.toml` に直接書く場合は、`[dependencies]` に次の行を追加します。

```toml
[dependencies]
rsshogi = "1.7.7"
```

### 用途別の Feature フラグ指定

デフォルトの構成で、盤面と指し手の基本型、SFEN の読み書き、局面操作、合法手生成、1 手詰め判定を利用できます。
定跡機能の `book` を有効にすると Zstandard の C 実装がビルドされるため、対象環境に対応した C コンパイラも必要です。

| 用途 | `Cargo.toml` の設定例 |
|---|---|
| 盤面、合法手、1 手詰め | `rsshogi = "1.7.7"` |
| 128 ビットの Zobrist キーと定跡の参照 | `rsshogi = { version = "1.7.7", features = ["hash-128", "book"] }` |
| 棋譜変換、定跡構築、学習データの入出力 | `rsshogi = { version = "1.7.7", features = ["records", "book"] }` |
| Policy ラベルの変換 | `rsshogi = { version = "1.7.7", features = ["policy-labels"] }` |
| 局面検証と SVG 描画 | `rsshogi = { version = "1.7.7", features = ["validation", "svg"] }` |

機能と依存関係の対応は [Cargo Feature フラグ一覧](../architecture.md#cargo-feature-フラグ一覧)で確認できます。

### Git リポジトリからの導入

Git リポジトリのソースを使うときは `git` を指定します。
同じソースでビルドできるよう、`rev` でコミットを指定するか、次の例のように `tag` でリリースを選びます。

```toml
[dependencies]
rsshogi = { git = "https://github.com/nyoki-mtl/rsshogi", tag = "v1.7.7", features = ["records"] }
```

## 次のステップ

最初の局面を作って指す手順は [クイックスタート](quickstart.md)を参照してください。
