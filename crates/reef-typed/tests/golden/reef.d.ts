// Written by `reef typed` from the source catalogs. Edit them, not this file.

import "i18next";
import "vue-i18n";

/** What each message is given, by its key. */
export interface ReefMessages {
  "app.greeting": { "0": string | number; "name": string | number };
  "app.title": Record<string, never>;
  "app.title.long": Record<string, never>;
  "app.title.short": Record<string, never>;
  "bad": Record<string, unknown>;
  "cart.items": { "count": number };
  "common:broken": Record<string, unknown>;
  "common:item": { "count": number };
  "common:place": { "count": number };
  "common:price": { "amount": number; "day": Date | number };
  "common:save": Record<string, never>;
  "common:welcome": { "name": string | number };
  "empty": Record<string, never>;
  "files": { "count": number };
  "kind": { "gender": string; "said": number };
  "link": Record<string, never>;
  "nav.home": Record<string, never>;
  "odd": { "x": number; "y": string | number };
  "steps.0": Record<string, never>;
  "steps.1": Record<string, never>;
  "when": { "at": Date | number; "who": string | number };
}

/** The key of a message. */
export type ReefKey = keyof ReefMessages;

declare module "vue-i18n" {
  export interface DefineLocaleMessage {
    "app": {
      "greeting": string;
      "title": string;
      "title.long": string;
      "title.short": string;
    };
    "bad": string;
    "cart": {
      "items": string;
    };
    "empty": string;
    "files": string;
    "kind": string;
    "link": string;
    "odd": string;
    "steps": {
      "0": string;
      "1": string;
    };
    "when": string;
  }
}

declare module "i18next" {
  interface CustomTypeOptions {
    defaultNS: "translation";
    resources: {
      "common": {
        "broken": "{{unclosed";
        "item_one": "{{count}} item";
        "item_other": "{{count}} items";
        "place_ordinal_one": "{{count}}st";
        "place_ordinal_other": "{{count}}th";
        "price": "{{amount, number}} on {{day, datetime}}";
        "save": "Save";
        "welcome": "Welcome, {{name}}! See $t(save).";
      };
      "translation": {
        "bad": string;
        "files": string;
        "kind": string;
        "nav": {
          "home": 'Home "sweet" home */';
        };
        "odd": string;
        "when": string;
      };
    };
  }
}
