# frozen_string_literal: true

require "minitest/autorun"
require "garu"

class GaruTest < Minitest::Test
  def test_version_and_capabilities
    assert_equal Garu::VERSION, Garu.native_version
    assert_operator Garu.embedded_model_bytes, :>, 100_000

    caps = Garu.capabilities
    assert_equal "garu-rb", caps["gem_name"]
    assert_equal "garu-ko-v1", caps["tokenizer_name"]
    assert_equal 1, caps["abi_version"]
    assert_equal Garu.embedded_model_bytes, caps["embedded_model_bytes"]
    assert_includes caps["operations"], "analyze_topn"
    assert_includes caps["operations"], "raw_tokenize"
  end

  def test_tokenize_and_pos_filter
    tokens = Garu.tokenize("한국어 형태소 분석기 메모리 최적화")
    refute_empty tokens
    assert(tokens.all? { |t| t.is_a?(String) && !t.empty? })

    filtered = Garu.tokenize("한국어 형태소 분석기", pos_filter: %w[NNG NNP])
    refute_empty filtered

    assert_equal [], Garu.tokenize("   ")
  end

  def test_raw_tokenize
    tokens = Garu.raw_tokenize("한국어 형태소 분석기를 사용합니다.")
    refute_empty tokens
  end

  def test_analyze_and_topn
    res = Garu.analyze("한국어 형태소 분석기")
    refute_empty res["tokens"]
    first = res["tokens"].first
    %w[text pos start end score].each do |key|
      assert first.key?(key), "missing key #{key}"
    end
    assert_kind_of Numeric, res["score"]
    assert_kind_of Numeric, res["elapsed_ms"]

    topn = Garu.analyze_topn("한국어 형태소 분석기", 3)
    refute_empty topn
    assert_operator topn.length, :<=, 3
  end

  def test_batches
    batch = Garu.analyze_batch(["한국어 형태소", "", "검색 엔진"])
    assert_equal 3, batch.length
    refute_empty batch[0]["tokens"]
    assert_equal [], batch[1]["tokens"]
    refute_empty batch[2]["tokens"]

    tok_batch = Garu.tokenize_batch(["한국어 형태소", "   ", "검색 엔진"])
    assert_equal 3, tok_batch.length
    refute_empty tok_batch[0]
    assert_equal [], tok_batch[1]
    refute_empty tok_batch[2]
  end

  def test_segment
    long = "가" * (Garu::DEFAULT_MAX_ANALYZE_CHARS + 10)
    segs = Garu.segment(long)
    assert_equal 2, segs.length
    assert_equal long, segs.join
  end

  def test_analyzer_instance
    analyzer = Garu::Analyzer.new
    refute analyzer.normalize_jamo?
    refute_empty analyzer.tokenize("한국어 형태소 분석기")
    refute_empty analyzer.raw_tokenize("한국어 형태소 분석기")
    refute_empty analyzer.analyze_topn("한국어 형태소 분석기", 2)

    jamo = Garu::Analyzer.new(normalize_jamo: true)
    assert jamo.normalize_jamo?
    refute_empty jamo.analyze("한국어 형태소")["tokens"]
  end

  def test_invoke_json_protocol
    res = Garu.invoke({
      "schema_version" => Garu::SCHEMA_VERSION,
      "operation" => "tokenize",
      "text" => "한국어 형태소 분석기"
    })
    assert_equal true, res["ok"]
    assert_equal "garu-ko-v1", res.dig("data", "tokenizer")
    refute_empty res.dig("data", "tokens")

    err = Garu.invoke({
      "schema_version" => Garu::SCHEMA_VERSION,
      "operation" => "nonexistent"
    })
    assert_equal false, err["ok"]
    assert_equal "unsupported_operation", err.dig("error", "code")
  end
end
