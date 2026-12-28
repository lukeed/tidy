type User = {
  /**
   * The slug of a user.
   *
   * @pattern ^[a-z]*\/(\*|b)$
   */
  slug: string;
  /** @pattern ^__a__\d+_b_* - 1.$ */
  code: string;
  /**
   * @minLength 1
   * @pattern ^[A-Z]{2}  \*[0-9]*\*$
   * @maxLength 36
   */
  key: string;
};
