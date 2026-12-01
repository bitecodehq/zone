# frozen_string_literal: true

require_relative '../signing_identity'
require_relative 'assertions'

include Assertions

developer_id = 'Developer ID Application: Bitecode Pty Ltd (ABCDE12345)'
developer_id_hash = '89ABCDEF0123456789ABCDEF0123456789ABCDEF'
distribution = 'Apple Distribution: Bitecode Pty Ltd (ABCDE12345)'
distribution_hash = '0123456789ABCDEF0123456789ABCDEF01234567'
development = 'Apple Development: Someone (FGHIJ67890)'

output = <<~OUTPUT
  1) #{distribution_hash} "#{distribution}"
  2) #{developer_id_hash} "#{developer_id}"
  3) FEDCBA9876543210FEDCBA9876543210FEDCBA98 "#{development}"
     3 valid identities found
OUTPUT

assert_equal developer_id_hash, SigningIdentity.find(output, kind: SigningIdentity::DEVELOPER_ID)
assert_equal distribution_hash, SigningIdentity.find(output, kind: 'Apple Distribution')

error = assert_raises(RuntimeError) do
  SigningIdentity.find("     0 valid identities found\n", kind: SigningIdentity::DEVELOPER_ID)
end
assert_includes error.message, SigningIdentity::DEVELOPER_ID

without_developer_id = <<~OUTPUT
  1) #{distribution_hash} "#{distribution}"
     1 valid identities found
OUTPUT
assert_raises(RuntimeError) { SigningIdentity.find(without_developer_id, kind: SigningIdentity::DEVELOPER_ID) }

named_like_developer_id = <<~OUTPUT
  1) #{distribution_hash} "Apple Distribution: #{SigningIdentity::DEVELOPER_ID} Pty Ltd (ABCDE12345)"
     1 valid identities found
OUTPUT
assert_raises(RuntimeError) { SigningIdentity.find(named_like_developer_id, kind: SigningIdentity::DEVELOPER_ID) }

second_developer_id = 'Developer ID Application: Bitecode Pty Ltd (KLMNO13579)'
second_developer_id_hash = 'FEDCBA9876543210FEDCBA9876543210FEDCBA98'
several = <<~OUTPUT
  1) #{developer_id_hash} "#{developer_id}"
  2) #{second_developer_id_hash} "#{second_developer_id}"
     2 valid identities found
OUTPUT
error = assert_raises(RuntimeError) { SigningIdentity.find(several, kind: SigningIdentity::DEVELOPER_ID) }
[developer_id, developer_id_hash, second_developer_id, second_developer_id_hash].each do |expected|
  assert_includes error.message, expected
end

puts 'signing_identity_test passed'
