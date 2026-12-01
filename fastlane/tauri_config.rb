# frozen_string_literal: true

require 'json'

class TauriConfig
  def self.write(path, config)
    json = JSON.generate(config)
    File.write(path, json)
    json
  end
end
