import { expect, test } from "nsh/test";
import { isNewer, parseVersion, pickOffer, releaseVersion, type Release } from "./version";

const v = (text: string) => parseVersion(text)!;

const PAGE = "https://github.com/DOHEX/OpenRose/releases/tag/";

function stable(version: string): Release {
  const tag = `v${version}`;
  return { tag_name: tag, name: version, draft: false, prerelease: false, html_url: PAGE + tag };
}

function beta(version: string): Release {
  return { ...stable(version), prerelease: true };
}

function nightly(version: string): Release {
  const name = `OpenRose nightly ${version}`;
  return { tag_name: "nightly", name, draft: false, prerelease: true, html_url: PAGE + "nightly" };
}

test("versions of the three channels parse, build metadata and a leading v aside", () => {
  expect(parseVersion("0.3.0")).toEqual({ major: 0, minor: 3, patch: 0, channel: "stable", pre: 0, text: "0.3.0" });
  expect(parseVersion("v0.3.0-beta.2")?.channel).toBe("beta");
  expect(parseVersion("v0.3.0-beta.2")?.pre).toBe(2);
  expect(parseVersion("0.3.0-dev.15+g1a2b3c4")?.channel).toBe("nightly");
  expect(parseVersion("0.3.0-dev.15+g1a2b3c4")?.pre).toBe(15);
  expect(parseVersion("0.3.0-rc.1")).toBe(null);
  expect(parseVersion("nightly")).toBe(null);
});

test("within a channel the order is semver's, build metadata ignored", () => {
  expect(isNewer(v("0.3.0"), v("0.2.0"))).toBe(true);
  expect(isNewer(v("0.2.1"), v("0.2.0"))).toBe(true);
  expect(isNewer(v("0.2.0"), v("0.2.0"))).toBe(false);
  expect(isNewer(v("0.3.0-beta.2"), v("0.3.0-beta.1"))).toBe(true);
  expect(isNewer(v("0.3.0-beta.10"), v("0.3.0-beta.9"))).toBe(true);
  expect(isNewer(v("0.3.0-dev.6+gaaaa"), v("0.3.0-dev.5+gbbbb"))).toBe(true);
  expect(isNewer(v("0.3.0-dev.5+gaaaa"), v("0.3.0-dev.5+gbbbb"))).toBe(false);
});

test("across channels the core decides, then stable passes both prereleases and the nightly passes a beta", () => {
  expect(isNewer(v("0.3.0-dev.5"), v("0.3.0-beta.1"))).toBe(true);
  expect(isNewer(v("0.3.0-beta.1"), v("0.3.0-dev.5"))).toBe(false);
  expect(isNewer(v("0.3.0"), v("0.3.0-beta.4"))).toBe(true);
  expect(isNewer(v("0.3.0"), v("0.3.0-dev.40"))).toBe(true);
  expect(isNewer(v("0.3.0-beta.1"), v("0.3.0"))).toBe(false);
  expect(isNewer(v("0.4.0-dev.2"), v("0.3.0"))).toBe(true);
  expect(isNewer(v("0.4.0-beta.1"), v("0.3.0-dev.80"))).toBe(true);
});

test("a release counts only when its tag, prerelease flag and page agree", () => {
  expect(releaseVersion(stable("0.3.0"))?.version.text).toBe("0.3.0");
  expect(releaseVersion(nightly("0.3.0-dev.7+gabc1234"))?.version.text).toBe("0.3.0-dev.7+gabc1234");
  expect(releaseVersion({ ...stable("0.3.0"), draft: true })).toBe(null);
  expect(releaseVersion({ ...stable("0.3.0"), prerelease: true })).toBe(null);
  expect(releaseVersion({ ...beta("0.3.0-beta.1"), prerelease: false })).toBe(null);
  expect(releaseVersion({ ...stable("0.3.0"), html_url: "https://example.com/v0.3.0" })).toBe(null);
  expect(releaseVersion({ ...nightly("0.3.0-dev.7"), name: "Nightly", body: "" })).toBe(null);
  expect(releaseVersion({ ...nightly("0.3.0-dev.7"), name: "Nightly", body: "Version: 0.3.0-dev.7+gabc" })?.version.pre).toBe(7);
  expect(releaseVersion(nightly("0.2.0-dev.312+g1a8fee9"))?.version.text).toBe("0.2.0-dev.312+g1a8fee9");
});

const releases: Release[] = [
  stable("0.2.0"),
  beta("0.3.0-beta.1"),
  nightly("0.3.0-dev.12+gccc"),
  beta("0.2.0-beta.2"),
];

test("stable follows stable releases alone", () => {
  expect(pickOffer(releases, "0.2.0-beta.2", "stable")?.version).toBe("0.2.0");
  expect(pickOffer(releases, "0.2.0", "stable")).toBe(null);
  expect(pickOffer([stable("0.2.1"), stable("0.3.0")], "0.2.0", "stable")?.version).toBe("0.3.0");
});

test("beta follows stable and beta releases", () => {
  expect(pickOffer(releases, "0.2.0", "beta")?.version).toBe("0.3.0-beta.1");
  expect(pickOffer(releases, "0.3.0-beta.1", "beta")).toBe(null);
});

test("nightly follows every channel and picks the highest version regardless of list order", () => {
  expect(pickOffer(releases, "0.2.0", "nightly")?.version).toBe("0.3.0-dev.12+gccc");
  expect(pickOffer(releases, "0.3.0-dev.11+gbbb", "nightly")?.version).toBe("0.3.0-dev.12+gccc");
  expect(pickOffer(releases, "0.3.0-dev.12+gccc", "nightly")).toBe(null);
  expect(pickOffer(releases, "0.3.0-beta.1", "nightly")?.version).toBe("0.3.0-dev.12+gccc");
  expect(pickOffer(releases, "0.3.0-beta.1", "beta")).toBe(null);
  expect(pickOffer([stable("0.2.0"), nightly("0.2.1-dev.200+gddd")], "0.1.0", "nightly")?.version).toBe("0.2.1-dev.200+gddd");
  expect(pickOffer([nightly("0.2.0-dev.188+geee"), stable("0.2.0")], "0.2.0-dev.180+gfff", "nightly")?.version).toBe("0.2.0");
});

test("a build with a version the channels do not use is offered nothing", () => {
  expect(pickOffer(releases, "0.3.0-rc.1", "nightly")).toBe(null);
});
