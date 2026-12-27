output "region" {
  value = var.region
}

output "media_bucket" {
  value = module.region_lock.media_bucket
}

output "database_id" {
  value = module.region_lock.database_id
}
