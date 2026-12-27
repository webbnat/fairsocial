export type CountryBrand = {
  protocolId: "fairsocial";
  displayName: string;
  localNames: Record<string, string>;
  countryCode: string;
  primaryDomain: string;
};

/** Demo pack used by the static web client. National deploys override via country.toml. */
export const demoBrand: CountryBrand = {
  protocolId: "fairsocial",
  displayName: "FairSocial Australia",
  localNames: {
    "en-AU": "FairSocial Australia",
  },
  countryCode: "AU",
  primaryDomain: "social.au",
};

export function localizedDisplayName(brand: CountryBrand, languageTag: string): string {
  if (brand.localNames[languageTag]) return brand.localNames[languageTag];
  const prefix = languageTag.split("-")[0];
  const match = Object.entries(brand.localNames).find(
    ([tag]) => tag === prefix || tag.startsWith(`${prefix}-`),
  );
  return match?.[1] ?? brand.displayName;
}
