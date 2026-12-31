/**
 * The translation options a task dialog holds while it is open, which the TranslationOptions
 * Svelte Component offers for the dialog to start a translation with.
 */

import {
  TRADITIONAL_CHINESE,
  currentResource,
  type Language,
  type ProjectView,
} from "#/ipc/project.ts";
import {
  translationCapabilities,
  translationSettings,
  type TranslationCapabilities,
  type TranslationOptions,
} from "#/ipc/translation.ts";

/** What a language model can do, which every option is offered for. */
const LANGUAGE_MODEL_CAPABILITIES: TranslationCapabilities = {
  has_glossary: true,
  has_rolling_summary: true,
  has_self_review: true,
};

export class TranslationChoices {
  /** The code of the Language to translate into. */
  language = $state<Language>("en");
  /** Whether the Language is kept to the translation shown, as when only some Segments are translated. */
  isLanguageFixed = $state(false);
  /** What the Model it will run with can do; an option beyond it stays off, whatever was chosen. */
  capabilities = $state<TranslationCapabilities>(LANGUAGE_MODEL_CAPABILITIES);
  hasSelfReview = $state(false);
  hasSummary = $state(false);
  /** The Rolling Summary's word limit, none while its field is empty. */
  summaryWords = $state<number | null>(100);
  isSimplifiedCleaned = $state(false);

  /**
   * Starts again from the Language the Project was last translated into, or keeps to
   * `fixedLanguage` with no Rolling Summary when only some Segments are translated into the
   * translation shown; the cleanup starts as the translation settings say.
   */
  reset(project: ProjectView, fixedLanguage: Language | null = null): void {
    const language = fixedLanguage ?? project.translation_language;
    if (language !== null) this.language = language;
    this.isLanguageFixed = fixedLanguage !== null;
    if (this.isLanguageFixed) this.hasSummary = false;
    void this.#checkCleanupAsSaved();
    void this.#readCapabilities();
  }

  /** Whether the Current Resource of `project` is already translated into the Language chosen. */
  isTranslated(project: ProjectView | null): boolean {
    return (currentResource(project)?.translation_languages ?? []).includes(
      this.language,
    );
  }

  /** Whether the cleanup is offered, which it is only for a translation into `zh-TW`. */
  get isCleanupOffered(): boolean {
    return this.language === TRADITIONAL_CHINESE;
  }

  /** Whether Self-Review is chosen and the Model can do it. */
  get isSelfReviewOn(): boolean {
    return this.hasSelfReview && this.capabilities.has_self_review;
  }

  /** Whether the Rolling Summary is chosen and the Model can keep one. */
  get isSummaryOn(): boolean {
    return this.hasSummary && this.capabilities.has_rolling_summary;
  }

  /** The options to translate with. */
  get options(): TranslationOptions {
    return {
      has_self_review: this.isSelfReviewOn,
      summary_word_limit: this.isSummaryOn ? Number(this.summaryWords) : null,
      is_simplified_cleaned: this.isCleanupOffered && this.isSimplifiedCleaned,
    };
  }

  /** Left as it is when the translation settings cannot be read; the settings panel tells of that. */
  async #checkCleanupAsSaved(): Promise<void> {
    try {
      this.isSimplifiedCleaned = (
        await translationSettings()
      ).is_simplified_cleaned;
    } catch {
      // Kept as it was.
    }
  }

  /** Every option is offered when it cannot be read; the translation then tells what is wrong. */
  async #readCapabilities(): Promise<void> {
    try {
      this.capabilities = await translationCapabilities();
    } catch {
      this.capabilities = LANGUAGE_MODEL_CAPABILITIES;
    }
  }
}
