# garu-rb

Native Ruby bindings for the [garu-core](https://github.com/ongjin/garu) Korean morphological analyzer, built with `magnus` and `rb_sys`.

The `codebook.gmdl` dictionary model (from `garu` v0.15.8) is embedded directly in the compiled binary so no external model file or environment variable is required at runtime.

## Installation

Add to your `Gemfile`:

```ruby
gem "garu-rb"
```

Or install directly:

```sh
gem install garu-rb
```

## Usage

```ruby
require "garu"

# Filtered morpheme tokenization (garu-ko-v1 defaults: NNG, NNP, VA, XR, SL, SH, SN)
Garu.tokenize("한국어 형태소 분석기 메모리 최적화")

# Custom POS filter
Garu.tokenize("한국어 형태소 분석기", pos_filter: %w[NNG NNP])

# Unfiltered surface tokens from garu-core
Garu.raw_tokenize("한국어 형태소 분석기를 사용합니다.")

# Detailed morphological analysis
Garu.analyze("한국어 형태소 분석기")
# => { "tokens" => [{ "text" => "...", "pos" => "NNG", "start" => 0, "end" => 3, "score" => ... }], "score" => ..., "elapsed_ms" => ... }

# N-best analyses
Garu.analyze_topn("한국어 형태소 분석기", 3)

# Batch APIs
Garu.tokenize_batch(["한국어 형태소", "검색 엔진"])
Garu.analyze_batch(["한국어 형태소", "검색 엔진"])

# UTF-8 whitespace-aware segmentation (default 512 chars)
Garu.segment(long_text, max_chars: 512)

# Explicit Analyzer instances (default embedded model or custom .gmdl)
analyzer = Garu::Analyzer.new(normalize_jamo: false)
analyzer.analyze("한국어 형태소 분석기")

custom = Garu::Analyzer.from_file("/path/to/custom.gmdl")
custom_bytes = Garu::Analyzer.from_bytes(File.binread("/path/to/custom.gmdl"))

# JSON protocol compatibility (omnia.garu.native.v1)
Garu.invoke({
  "schema_version" => Garu::SCHEMA_VERSION,
  "operation" => "tokenize",
  "text" => "한국어 형태소 분석기"
})
```

## License

MIT License. Copyright (c) 2026 Tim Lee <hwiorn@gmail.com>.
