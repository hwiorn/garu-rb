# frozen_string_literal: true

require_relative "lib/garu/version"

Gem::Specification.new do |spec|
  spec.name = "garu-rb"
  spec.version = Garu::VERSION
  spec.authors = ["Tim Lee"]
  spec.email = ["hwiorn@gmail.com"]

  spec.summary = "Native Ruby bindings for the garu Korean morphological analyzer"
  spec.description = <<~DESC
    garu-rb exposes the garu-core Korean morphological analyzer to Ruby through
    a native extension (built with magnus and rb_sys) with the codebook.gmdl
    dictionary model embedded directly in the compiled binary.
  DESC
  spec.homepage = "https://github.com/hwiorn/garu-rb"
  spec.license = "MIT"
  spec.required_ruby_version = ">= 3.1"

  spec.files = Dir[
    "lib/**/*.rb",
    "ext/**/*.{rs,toml,rb,gmdl}",
    "Cargo.toml",
    "Cargo.lock",
    "sig/**/*.rbs",
    "LICENSE",
    "README.md"
  ]
  spec.require_paths = ["lib"]
  spec.extensions = ["ext/garu_rb/extconf.rb"]

  spec.add_dependency "rb_sys", "~> 0.9.97"

  spec.add_development_dependency "minitest", "~> 5.25"
  spec.add_development_dependency "rake", "~> 13.0"
  spec.add_development_dependency "rake-compiler", "~> 1.2"
  spec.add_development_dependency "rbs", ">= 3.6", "< 5"

  spec.metadata["rubygems_mfa_required"] = "true"
  spec.metadata["cargo_crate_name"] = "garu_rb"
  spec.metadata["source_code_uri"] = spec.homepage
  spec.metadata["bug_tracker_uri"] = "#{spec.homepage}/issues"
end
