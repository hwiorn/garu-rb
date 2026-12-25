# frozen_string_literal: true

require "garu"

spec = Gem.loaded_specs.fetch("garu-rb")
abort "version mismatch" unless Garu.native_version == Garu::VERSION && spec.version.to_s == Garu::VERSION
abort "expected precompiled gem" unless spec.extensions.empty?
tokens = Garu.tokenize("한국어 형태소 분석기")
abort "no tokens" if tokens.empty?
puts "garu-rb verified: #{tokens.join(' ')}"
