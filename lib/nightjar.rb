# frozen_string_literal: true

require_relative "nightjar/version"

module Nightjar
  class Error < StandardError; end
  class Finished < Error; end
end

require_relative "nightjar/nightjar"
