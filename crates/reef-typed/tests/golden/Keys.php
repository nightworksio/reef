<?php

// Written by `reef typed` from the source catalogs. Edit them, not this file.

declare(strict_types=1);

namespace App\Lang;

/** The key of each message, for `__()`, `trans()` and `trans_choice()`. */
final class Keys
{
    /** It's $5 *\/ ?> now */
    public const IT_S_5_NOW = 'It\'s $5 */ ?> now';
    /** Welcome back, :name! */
    public const WELCOME_BACK_NAME = 'Welcome back, :name!';
    /**
     * {0}: No apples
     * [1,*]: :count apples
     */
    public const AUTH_APPLES = 'auth.apples';
    /** A word PHP keeps */
    public const AUTH_CLASS = 'auth.class';
    /** These credentials do not match our records. */
    public const AUTH_FAILED = 'auth.failed';
    /** Too many attempts. Try again in :seconds seconds. */
    public const AUTH_THROTTLE = 'auth.throttle';
    /** Rate */
    public const TAX_PAGE_RATE = 'tax::page.rate';
    /** Tax for :Name */
    public const TAX_PAGE_TITLE = 'tax::page.title';
}
