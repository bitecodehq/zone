# frozen_string_literal: true

require 'stringio'
require 'tempfile'
require_relative '../github_environment'
require_relative 'assertions'

include Assertions

Tempfile.create('github_env') do |file|
  file.write("EXISTING=value\n")
  file.flush
  output = StringIO.new
  environment = GithubEnvironment.new(path: file.path, output: output)

  environment.export('SECRET', 'hidden', secret: true)
  assert_equal "::add-mask::hidden\n", output.string
  assert_equal "EXISTING=value\nSECRET=hidden\n", File.read(file.path)

  environment.export('PLAIN', 'shown', secret: false)
  assert_equal "::add-mask::hidden\n", output.string
  assert_equal "EXISTING=value\nSECRET=hidden\nPLAIN=shown\n", File.read(file.path)

  assert_raises(ArgumentError) { environment.export('EMPTY', '', secret: true) }
  assert_raises(ArgumentError) { environment.export('NIL', nil, secret: true) }
  assert_raises(ArgumentError) { environment.export('NEWLINE', "first\nsecond", secret: true) }
  assert_raises(ArgumentError) { environment.export('RETURN', "first\rsecond", secret: false) }
  assert_equal "::add-mask::hidden\n", output.string
  assert_equal "EXISTING=value\nSECRET=hidden\nPLAIN=shown\n", File.read(file.path)
end

Tempfile.create('github_env') do |file|
  ordered = Class.new do
    attr_reader :events

    def initialize(path)
      @path = path
      @events = []
    end

    def write(text)
      @events << [:mask, File.read(@path), text]
    end

    def flush; end
  end.new(file.path)

  GithubEnvironment.new(path: file.path, output: ordered).export('SECRET', 'hidden', secret: true)
  assert_equal [[:mask, '', "::add-mask::hidden\n"]], ordered.events
  assert_equal "SECRET=hidden\n", File.read(file.path)
end

puts 'github_environment_test passed'
