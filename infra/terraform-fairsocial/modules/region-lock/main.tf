variable "country_code" { type = string }
variable "region" { type = string }
variable "allowed_cloud_regions" { type = list(string) }
variable "project" { type = string }

resource "terraform_data" "assert_region" {
  lifecycle {
    precondition {
      condition     = contains(var.allowed_cloud_regions, var.region)
      error_message = "Compute/storage/database/safety classifiers must stay in ${join(",", var.allowed_cloud_regions)}."
    }
  }
}

resource "aws_s3_bucket" "media" {
  bucket = "${var.project}-${var.country_code}-media"
  tags = {
    Country     = var.country_code
    Residency   = "enforced"
    DataClass   = "cloaked-media"
  }
  depends_on = [terraform_data.assert_region]
}

resource "aws_s3_bucket_public_access_block" "media" {
  bucket                  = aws_s3_bucket.media.id
  block_public_acls       = true
  block_public_policy     = true
  ignore_public_acls      = true
  restrict_public_buckets = true
}

resource "aws_db_instance" "primary" {
  identifier             = "${var.project}-${var.country_code}-db"
  engine                 = "postgres"
  instance_class         = "db.t4g.medium"
  allocated_storage      = 50
  username               = "fairsocial"
  password               = "change-me-via-sealed-secret"
  skip_final_snapshot    = true
  publicly_accessible    = false
  storage_encrypted      = true
  availability_zone      = "${var.region}a"
  tags = {
    Country   = var.country_code
    Residency = "enforced"
  }
  depends_on = [terraform_data.assert_region]
}

resource "aws_instance" "safety_classifier" {
  ami           = "ami-domestic-placeholder"
  instance_type = "g4dn.xlarge"
  availability_zone = "${var.region}a"
  tags = {
    Name      = "${var.project}-${var.country_code}-safety"
    Country   = var.country_code
    Role      = "local-safety-classifier"
    Residency = "enforced"
  }
  depends_on = [terraform_data.assert_region]
}

output "media_bucket" { value = aws_s3_bucket.media.bucket }
output "database_id" { value = aws_db_instance.primary.id }
