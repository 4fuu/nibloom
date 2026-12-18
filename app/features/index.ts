import { registerFeature } from "../shell/api";
import { exampleFeature } from "./example";

/**
 * The feature areas the shell mounts. Add each new area's definition here;
 * nothing else in the app imports a feature's internals.
 */
export const features = [exampleFeature];

export function registerFeatures(): void {
  for (const feature of features) registerFeature(feature);
}
