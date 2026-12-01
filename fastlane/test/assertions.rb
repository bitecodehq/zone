# frozen_string_literal: true

module Assertions
  def assert(condition, message)
    return if condition

    raise message
  end

  def assert_equal(expected, actual)
    return if expected == actual

    raise "Expected #{expected.inspect}, got #{actual.inspect}"
  end

  def assert_nil(actual)
    return if actual.nil?

    raise "Expected nil, got #{actual.inspect}"
  end

  def assert_includes(collection, item)
    return if collection.include?(item)

    raise "Expected #{collection.inspect} to include #{item.inspect}"
  end

  def assert_raises(error)
    yield
  rescue error => raised
    raised
  else
    raise "Expected #{error}"
  end
end
