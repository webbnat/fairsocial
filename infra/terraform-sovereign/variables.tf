variable "country_code" {
  type        = string
  description = "Country pack code: au, uk, or ca"
}

variable "region" {
  type        = string
  description = "Must be one of country.toml allowed_cloud_regions"
}

variable "allowed_cloud_regions" {
  type        = list(string)
  description = "Copied from country.toml infrastructure.allowed_cloud_regions"
}

variable "project" {
  type    = string
  default = "sovereign-net"
}
