package fairsocial.regionlock

# Fail if any resource region is outside the country pack allow-list.
deny[msg] {
  allowed := input.allowed_cloud_regions
  region := input.region
  not allowed[_] == region
  msg := sprintf("region %s is not allowed", [region])
}

deny[msg] {
  input.data_residency_enforced != true
  msg := "data residency must be enforced"
}
