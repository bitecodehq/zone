# frozen_string_literal: true

require 'fastlane'

class ActionRecorder < Fastlane::Runner
  Call = Struct.new(:name, :options, keyword_init: true)

  attr_reader :calls

  def initialize(responses = {})
    super()
    @responses = responses
    @calls = []
  end

  def trigger_action_by_name(method_sym, _custom_dir, _from_action, *arguments)
    options = arguments.first || {}
    @calls << Call.new(name: method_sym, options: options)
    response = @responses[method_sym]
    response.respond_to?(:call) ? response.call(options) : response
  end

  def names
    @calls.map(&:name)
  end

  def options(name)
    found = @calls.select { |call| call.name == name }
    raise "Expected one #{name} call, got #{found.length}" unless found.length == 1

    found.first.options
  end
end
