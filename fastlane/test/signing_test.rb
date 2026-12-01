# frozen_string_literal: true

require_relative '../signing'
require_relative 'assertions'

include Assertions

error = assert_raises(ArgumentError) { Signing.team_id({}) }
assert_includes error.message, Signing::TEAM_VARIABLE

error = assert_raises(ArgumentError) { Signing.team_id({ Signing::TEAM_VARIABLE => '' }) }
assert_includes error.message, Signing::TEAM_VARIABLE

assert_equal 'ABCDE12345', Signing.team_id({ Signing::TEAM_VARIABLE => 'ABCDE12345' })

assert_equal 'ZONE_SIGNING_BUCKET', Signing::BUCKET_VARIABLE
assert_equal 'bitecode-zone-signing', Signing.bucket({})
assert_equal 'bitecode-zone-signing', Signing.bucket({ Signing::BUCKET_VARIABLE => '' })
assert_equal 'other-bucket', Signing.bucket({ Signing::BUCKET_VARIABLE => 'other-bucket' })

assert_equal 'ZONE_SIGNING_REGION', Signing::REGION_VARIABLE
assert_equal 'ap-southeast-2', Signing.region({})
assert_equal 'ap-southeast-2', Signing.region({ Signing::REGION_VARIABLE => '' })
assert_equal 'us-east-1', Signing.region({ Signing::REGION_VARIABLE => 'us-east-1' })

assert_equal(
  {
    storage_mode: 's3',
    s3_bucket: 'bitecode-zone-signing',
    s3_region: 'ap-southeast-2',
    team_id: 'ABCDE12345',
  },
  Signing.storage({ Signing::TEAM_VARIABLE => 'ABCDE12345' }),
)
assert_equal(
  {
    storage_mode: 's3',
    s3_bucket: 'other-bucket',
    s3_region: 'us-east-1',
    team_id: 'ABCDE12345',
  },
  Signing.storage(
    {
      Signing::TEAM_VARIABLE => 'ABCDE12345',
      Signing::BUCKET_VARIABLE => 'other-bucket',
      Signing::REGION_VARIABLE => 'us-east-1',
    },
  ),
)
assert_raises(ArgumentError) { Signing.storage({}) }

puts 'signing_test passed'
