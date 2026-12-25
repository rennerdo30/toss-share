import { docsSchema } from "@astrojs/starlight/schema";
import { glob } from "astro/loaders";
import { defineCollection } from "astro:content";

export const collections = {
  docs: defineCollection({
    // Like Starlight's docsLoader, but it also skips names that start with a
    // dot. macOS adds such files next to every page on ExFAT drives.
    loader: glob({ base: "./src/content/docs", pattern: "**/[^_.]*.{md,mdx}" }),
    schema: docsSchema(),
  }),
};
