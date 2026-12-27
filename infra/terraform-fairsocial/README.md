# FairSocial Terraform

Region-locked infrastructure for a national FairSocial deployment.

```bash
cd infra/terraform-fairsocial
terraform init
terraform plan -var-file=countries/au.tfvars
```

`main.tf` refuses any `region` that is not listed in `allowed_cloud_regions` from the matching `country.toml` pack. OPA policy: `policies/region-lock.rego`.

Australia: `ap-southeast-2`, `ap-southeast-4`  
United Kingdom: `eu-west-2`  
Canada: `ca-central-1`, `ca-west-1`
