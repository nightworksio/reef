// Written by `reef typed` from the source catalogs. Edit them, not this file.

import "i18next";
import "vue-i18n";

/** What each message is given, by its key. */
export interface ReefMessages {
  /** Hello {name}, you have {0} new */
  "app.greeting": { "0": string | number; "name": string | number };
  /** Reef */
  "app.title": Record<string, never>;
  /** Reef, the translator */
  "app.title.long": Record<string, never>;
  /** R */
  "app.title.short": Record<string, never>;
  /** {oops */
  "bad": Record<string, unknown>;
  /**
   * {0}: no items
   * {1}: one item
   * otherwise: {count} items
   */
  "cart.items": { "count": number };
  /** {{unclosed */
  "common:broken": Record<string, unknown>;
  /**
   * one: {{count}} item
   * other: {{count}} items
   */
  "common:item": { "count": number };
  /**
   * ordinal one: {{count}}st
   * ordinal other: {{count}}th
   */
  "common:place": { "count": number };
  /** {{amount, number}} on {{day, datetime}} */
  "common:price": { "amount": number; "day": Date | number };
  /** Save */
  "common:save": Record<string, never>;
  /** Welcome, {{name}}! See $t(save). */
  "common:welcome": { "name": string | number };
  "empty": Record<string, never>;
  /** {count, plural, one {# file} other {# files}} */
  "files": { "count": number };
  /** {gender, select, female {She} other {They}} said {said, number} */
  "kind": { "gender": string; "said": number };
  /** @:app.title */
  "link": Record<string, never>;
  /** Home "sweet" home *\/ */
  "nav.home": Record<string, never>;
  /** {x} {x, number} {y, date} {y, number} */
  "odd": { "x": number; "y": string | number };
  /** One */
  "steps.0": Record<string, never>;
  /** Two */
  "steps.1": Record<string, never>;
  /** {at, date, short}: {who} */
  "when": { "at": Date | number; "who": string | number };
}

/** The key of a message. */
export type ReefKey = keyof ReefMessages;

declare module "vue-i18n" {
  export interface DefineLocaleMessage {
    "app": {
      /** Hello {name}, you have {0} new */
      "greeting": string;
      /** Reef */
      "title": string;
      /** Reef, the translator */
      "title.long": string;
      /** R */
      "title.short": string;
    };
    /** {oops */
    "bad": string;
    "cart": {
      /**
       * {0}: no items
       * {1}: one item
       * otherwise: {count} items
       */
      "items": string;
    };
    "empty": string;
    /** {count, plural, one {# file} other {# files}} */
    "files": string;
    /** {gender, select, female {She} other {They}} said {said, number} */
    "kind": string;
    /** @:app.title */
    "link": string;
    /** {x} {x, number} {y, date} {y, number} */
    "odd": string;
    "steps": {
      /** One */
      "0": string;
      /** Two */
      "1": string;
    };
    /** {at, date, short}: {who} */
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
        /** {oops */
        "bad": string;
        /** {count, plural, one {# file} other {# files}} */
        "files": string;
        /** {gender, select, female {She} other {They}} said {said, number} */
        "kind": string;
        "nav": {
          "home": 'Home "sweet" home */';
        };
        /** {x} {x, number} {y, date} {y, number} */
        "odd": string;
        /** {at, date, short}: {who} */
        "when": string;
      };
    };
  }
}
