locals {
  region_allowed = contains(var.allowed_cloud_regions, var.region)
}

resource "terraform_data" "region_lock" {
  input = var.region
  lifecycle {
    precondition {
      condition     = local.region_allowed
      error_message = "Region ${var.region} is not in allowed_cloud_regions for ${var.country_code}."
    }
  }
}

provider "aws" {
  region = var.region
}

module "region_lock" {
  source                = "./modules/region-lock"
  country_code          = var.country_code
  region                = var.region
  allowed_cloud_regions = var.allowed_cloud_regions
  project               = var.project
  depends_on            = [terraform_data.region_lock]
}
