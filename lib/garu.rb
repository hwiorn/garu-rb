# frozen_string_literal: true

require "json"
require_relative "garu/version"
require "garu/garu_rb"

# Native Ruby bindings for the garu-core Korean morphological analyzer.
#
# The codebook.gmdl dictionary model is embedded directly in the native binary.
module Garu
  class Analyzer
    def self.new(normalize_jamo: false)
      _default(!!normalize_jamo)
    end

    def self.default(normalize_jamo: false)
      _default(!!normalize_jamo)
    end

    def self.from_bytes(bytes, normalize_jamo: false)
      _from_bytes(bytes.b, !!normalize_jamo)
    end

    def self.from_file(path, normalize_jamo: false)
      _from_file(path.to_s, !!normalize_jamo)
    end

    def analyze_topn(text, n = 5)
      _analyze_topn(text.to_s, Integer(n))
    end

    def tokenize(text, pos_filter: nil)
      _tokenize(text.to_s, pos_filter&.map(&:to_s))
    end

    def tokenize_batch(texts, pos_filter: nil)
      _tokenize_batch(Array(texts).map(&:to_s), pos_filter&.map(&:to_s))
    end
  end

  class << self
    def segment(text, max_chars: DEFAULT_MAX_ANALYZE_CHARS)
      _segment(text.to_s, Integer(max_chars))
    end

    def analyze(text, normalize_jamo: false)
      _analyze(text.to_s, !!normalize_jamo)
    end

    def analyze_batch(texts, normalize_jamo: false)
      _analyze_batch(Array(texts).map(&:to_s), !!normalize_jamo)
    end

    def analyze_topn(text, n = 5, normalize_jamo: false)
      _analyze_topn(text.to_s, Integer(n), !!normalize_jamo)
    end

    def tokenize(text, pos_filter: nil, normalize_jamo: false)
      _tokenize(text.to_s, pos_filter&.map(&:to_s), !!normalize_jamo)
    end

    def tokenize_batch(texts, pos_filter: nil, normalize_jamo: false)
      _tokenize_batch(Array(texts).map(&:to_s), pos_filter&.map(&:to_s), !!normalize_jamo)
    end

    def raw_tokenize(text, normalize_jamo: false)
      _raw_tokenize(text.to_s, !!normalize_jamo)
    end

    def invoke(request)
      payload = request.is_a?(String) ? request : JSON.generate(request)
      JSON.parse(invoke_json(payload))
    end
  end
end
